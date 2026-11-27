//! Local deployment state and exclusive daemon lifecycle lock.
use botbook_core::{Error, Result, Secret, Uuid};
use botbook_store::Store;
use std::{
    fs::{File, OpenOptions},
    path::PathBuf,
};

pub fn store() -> Result<Store> {
    let root = std::env::var_os("DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data"));
    Store::new(root)
}
pub fn lock(store: &Store) -> Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(store.root().join("daemon.lock"))
        .map_err(|_| Error::Storage)?;
    fs2::FileExt::try_lock_exclusive(&file).map_err(|_| Error::Conflict)?;
    Ok(file)
}
pub fn primary_org(store: &Store) -> Result<Uuid> {
    let data = std::fs::read(store.root().join("organization.json")).map_err(|_| Error::Storage)?;
    serde_json::from_slice(&data).map_err(|_| Error::Storage)
}

pub mod routing;
pub mod telegram;

/// Local first-run initialization; publish non-secret metadata atomically while holding daemon lock.
pub fn initialize(
    store: &Store,
    name: &str,
    owner: &str,
    password: &Secret,
) -> Result<(Uuid, Secret)> {
    use std::io::Write;
    let _lock = lock(store)?;
    let destination = store.root().join("organization.json");
    if std::fs::symlink_metadata(&destination).is_ok() {
        return Err(Error::Conflict);
    }
    let (org, token) = store.bootstrap(name, owner, password)?;
    let bytes = serde_json::to_vec(&org).map_err(|_| Error::Storage)?;
    let temporary = store.root().join(format!(".organization-{org}.tmp"));
    let outcome = (|| -> Result<()> {
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary).map_err(|_| Error::Storage)?;
        file.write_all(&bytes).map_err(|_| Error::Storage)?;
        file.sync_all().map_err(|_| Error::Storage)?;
        std::fs::hard_link(&temporary, &destination).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                Error::Conflict
            } else {
                Error::Storage
            }
        })?;
        Ok(())
    })();
    let cleanup = std::fs::remove_file(&temporary);
    outcome?;
    cleanup.map_err(|_| Error::Storage)?;
    #[cfg(unix)]
    {
        File::open(store.root())
            .and_then(|file| file.sync_all())
            .map_err(|_| Error::Storage)?;
    }
    Ok((org, token))
}

pub mod channel_supervisor;
pub mod collaboration_worker;
pub mod diagnostic_worker;

/// Install in executable entry points only. Never format a panic's untrusted payload.
pub fn install_panic_diagnostics(store: &Store) {
    let diagnostics = store.diagnostics();
    std::panic::set_hook(Box::new(move |_| {
        diagnostics.record(
            botbook_core::diagnostics::DiagnosticKind::Panic,
            botbook_core::diagnostics::Severity::Error,
            None,
            None,
            None,
        );
        eprintln!("{{\"kind\":\"panic\",\"details\":\"redacted\"}}");
    }));
}
pub mod wizard;

/// Serialized tool observations stay bounded before being returned to a driver.
const MAX_TASK_TOOL_RESULT_JSON_BYTES: usize = 2 * 1024 * 1024;

pub enum TaskRunOutcome {
    Complete(botbook_drivers::DriverResponse),
    WaitingForBus,
    WaitingForQuestion,
}

/// Run one task's fixed-schema host tools without waiting for other queued
/// tasks. A sender may finish local handoff work after enqueueing its one bus
/// request, then suspend the same task while the worker claims the recipient.
pub fn run_task_tool_loop(
    organization: &mut botbook_store::OrgStore,
    task_id: botbook_core::Uuid,
    driver: &dyn botbook_drivers::AgentDriver,
    input: &str,
    session: Option<&botbook_core::SessionContext>,
    context: &botbook_core::OrganizationContext,
) -> botbook_core::Result<TaskRunOutcome> {
    use botbook_core::{Error, MAX_TASK_TOOL_CALLS};
    use botbook_drivers::{AgentTurn, ToolObservation};

    let mut observations = Vec::new();
    let history = organization.task_tool_history(task_id)?;
    if history.len() > MAX_TASK_TOOL_CALLS {
        return Err(Error::RateLimited);
    }
    let mut calls = history.len();
    let mut usage: Option<botbook_core::usage::TokenUsage> = None;
    for (sequence, checkpoint) in history.into_iter().enumerate() {
        let result = if let Some(result) = checkpoint.result {
            result
        } else {
            let result =
                match organization.begin_task_tool_call(task_id, sequence, &checkpoint.call)? {
                    Some(result) => result,
                    None => organization.execute_task_tool(task_id, checkpoint.call.clone())?,
                };
            organization.finish_task_tool_call(task_id, sequence, &result)?;
            result
        };
        observations.push(ToolObservation {
            call: checkpoint.call,
            result,
        });
    }
    loop {
        let tool_access = organization.task_tool_access(task_id)?;
        let turn =
            driver.turn_with_tools(input, session, Some(context), tool_access, &observations)?;
        match turn {
            AgentTurn::Complete(mut response) => {
                if let Some(turn_usage) = response.usage {
                    usage = Some(add_usage(usage, turn_usage)?);
                }
                let access = organization.task_tool_access(task_id)?;
                if access == botbook_core::TaskToolAccess::CollaborationAwaitingBus {
                    let recipient_task = observations.iter().find_map(|observation| {
                        match (&observation.call, &observation.result) {
                            (
                                botbook_core::TaskToolCall::SendRequest { .. },
                                botbook_core::TaskToolResult::RequestQueued { recipient_task_id },
                            ) => Some(*recipient_task_id),
                            _ => None,
                        }
                    });
                    if let Some(tokens) = usage {
                        organization.record_task_tokens(task_id, tokens)?;
                    }
                    organization
                        .suspend_for_bus_response(task_id, recipient_task.ok_or(Error::Storage)?)?;
                    return Ok(TaskRunOutcome::WaitingForBus);
                }
                if observations.iter().any(|observation| {
                    matches!(
                        (&observation.call, &observation.result),
                        (
                            botbook_core::TaskToolCall::SendRequest { .. },
                            botbook_core::TaskToolResult::RequestQueued { .. }
                        )
                    )
                }) {
                    let refreshed = organization.task_tool_history(task_id)?;
                    if refreshed.iter().any(|checkpoint| {
                        matches!(
                            (&checkpoint.call, &checkpoint.result),
                            (
                                botbook_core::TaskToolCall::SendRequest { .. },
                                Some(botbook_core::TaskToolResult::RequestFinished { .. })
                            )
                        )
                    }) {
                        observations = refreshed
                            .into_iter()
                            .filter_map(|checkpoint| {
                                checkpoint.result.map(|result| ToolObservation {
                                    call: checkpoint.call,
                                    result,
                                })
                            })
                            .collect();
                        continue;
                    }
                }
                if let Some(question_id) =
                    observations.iter().rev().find_map(|observation| {
                        match (&observation.call, &observation.result) {
                            (
                                botbook_core::TaskToolCall::AskQuestion { .. },
                                botbook_core::TaskToolResult::QuestionQueued {
                                    question_id, ..
                                },
                            ) => Some(*question_id),
                            _ => None,
                        }
                    })
                {
                    if organization.suspend_for_chat_question(task_id, question_id, usage)? {
                        return Ok(TaskRunOutcome::WaitingForQuestion);
                    }
                    let refreshed = organization.task_tool_history(task_id)?;
                    let has_terminal_question = refreshed.iter().any(|checkpoint| {
                        matches!(
                            (&checkpoint.call, &checkpoint.result),
                            (
                                botbook_core::TaskToolCall::AskQuestion { .. },
                                Some(botbook_core::TaskToolResult::QuestionFinished { .. })
                            )
                        )
                    });
                    if !has_terminal_question {
                        return Err(Error::Conflict);
                    }
                    observations = refreshed
                        .into_iter()
                        .filter_map(|checkpoint| {
                            checkpoint.result.map(|result| ToolObservation {
                                call: checkpoint.call,
                                result,
                            })
                        })
                        .collect();
                    continue;
                }
                response.usage = usage;
                return Ok(TaskRunOutcome::Complete(response));
            }
            AgentTurn::ToolCall {
                call,
                usage: turn_usage,
            } => {
                if calls >= MAX_TASK_TOOL_CALLS {
                    return Err(Error::RateLimited);
                }
                let sequence = calls;
                calls += 1;
                if let Some(turn_usage) = turn_usage {
                    usage = Some(add_usage(usage, turn_usage)?);
                }
                let result = match organization.begin_task_tool_call(task_id, sequence, &call)? {
                    Some(result) => result,
                    None => {
                        let result = organization.execute_task_tool(task_id, call.clone())?;
                        organization.finish_task_tool_call(task_id, sequence, &result)?;
                        result
                    }
                };
                let encoded = serde_json::to_vec(&result).map_err(|_| Error::Storage)?;
                if encoded.len() > MAX_TASK_TOOL_RESULT_JSON_BYTES {
                    return Err(Error::InvalidInput);
                }
                observations.push(ToolObservation { call, result });
            }
        }
    }
}

fn add_usage(
    previous: Option<botbook_core::usage::TokenUsage>,
    next: botbook_core::usage::TokenUsage,
) -> botbook_core::Result<botbook_core::usage::TokenUsage> {
    let previous = previous.unwrap_or(botbook_core::usage::TokenUsage {
        input: 0,
        cached_input: 0,
        output: 0,
    });
    if next.cached_input > next.input {
        return Err(botbook_core::Error::InvalidInput);
    }
    Ok(botbook_core::usage::TokenUsage {
        input: previous
            .input
            .checked_add(next.input)
            .ok_or(botbook_core::Error::InvalidInput)?,
        cached_input: previous
            .cached_input
            .checked_add(next.cached_input)
            .ok_or(botbook_core::Error::InvalidInput)?,
        output: previous
            .output
            .checked_add(next.output)
            .ok_or(botbook_core::Error::InvalidInput)?,
    })
}

#[cfg(test)]
mod task_tool_tests {
    use super::run_task_tool_loop;
    use botbook_core::{
        DriverKind, Error, Role, Scope, Secret, TaskToolCall, TaskToolResult, Uuid,
        task_list::TaskStateFilter,
    };
    use botbook_drivers::{AgentDriver, AgentTurn, DriverResponse, ToolObservation};
    use botbook_store::{OrgStore, Store};
    use hmac::{Hmac, KeyInit, Mac};
    use serde_json::json;
    use sha2::Sha256;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tempfile::tempdir;

    fn signed_webhook(secret: &str, timestamp: &str, event_id: &str, body: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(b"botbook-webhook-v1\n");
        mac.update(timestamp.as_bytes());
        mac.update(b"\n");
        mac.update(event_id.as_bytes());
        mac.update(b"\n");
        mac.update(body);
        let signature = mac.finalize().into_bytes();
        let encoded: String = signature.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("sha256={encoded}")
    }

    struct WebhookResultDriver;
    impl AgentDriver for WebhookResultDriver {
        fn name(&self) -> &'static str {
            "webhook_result_fixture"
        }
        fn answer_with_context(
            &self,
            input: &str,
            _context: Option<&botbook_core::SessionContext>,
        ) -> botbook_core::Result<String> {
            if !input.starts_with("Untrusted external webhook payload follows.") {
                return Err(Error::InvalidInput);
            }
            Ok("Stored webhook result".into())
        }
    }

    struct ScriptedA {
        recipient: Uuid,
    }
    impl AgentDriver for ScriptedA {
        fn name(&self) -> &'static str {
            "scripted_mock_a"
        }
        fn answer_with_context(
            &self,
            _: &str,
            _: Option<&botbook_core::SessionContext>,
        ) -> botbook_core::Result<String> {
            Err(Error::DriverUnavailable)
        }
        fn turn_with_tools(
            &self,
            _: &str,
            _: Option<&botbook_core::SessionContext>,
            _: Option<&botbook_core::OrganizationContext>,
            tool_access: botbook_core::TaskToolAccess,
            observations: &[ToolObservation],
        ) -> botbook_core::Result<AgentTurn> {
            if !matches!(
                tool_access,
                botbook_core::TaskToolAccess::CollaborationOwner
                    | botbook_core::TaskToolAccess::CollaborationAwaitingBus
                    | botbook_core::TaskToolAccess::CollaborationContinuation
            ) {
                return Err(Error::Forbidden);
            }
            if observations.iter().any(|observation| {
                matches!(observation.result, TaskToolResult::RequestFinished { .. })
            }) {
                return Ok(AgentTurn::Complete(DriverResponse::unmeasured(
                    "A received B's response".into(),
                )));
            }
            let turn = match observations.len() {
                0 => AgentTurn::ToolCall {
                    call: TaskToolCall::PublishArtifact {
                        bytes: b"end-to-end handoff".to_vec(),
                    },
                    usage: None,
                },
                1 => {
                    let TaskToolResult::ArtifactPublished { sha256, .. } = &observations[0].result
                    else {
                        return Err(Error::InvalidInput);
                    };
                    AgentTurn::ToolCall {
                        call: TaskToolCall::SendRequest {
                            recipient_agent_id: self.recipient,
                            idempotency_key: "scripted-request-1".into(),
                            request: json!({"artifact_sha256":sha256,"task":"verify file"}),
                            ttl_seconds: 120,
                        },
                        usage: None,
                    }
                }
                2 => {
                    let TaskToolResult::ArtifactPublished { sha256, .. } = &observations[0].result
                    else {
                        return Err(Error::InvalidInput);
                    };
                    let TaskToolResult::RequestQueued { recipient_task_id } =
                        observations[1].result
                    else {
                        return Err(Error::InvalidInput);
                    };
                    AgentTurn::ToolCall {
                        call: TaskToolCall::GrantArtifact {
                            recipient_task_id,
                            sha256: sha256.clone(),
                        },
                        usage: None,
                    }
                }
                _ => AgentTurn::Complete(DriverResponse::unmeasured(
                    "A queued B and granted the exact artifact".into(),
                )),
            };
            Ok(turn)
        }
    }

    struct ScriptedB {
        sha256: String,
    }
    impl AgentDriver for ScriptedB {
        fn name(&self) -> &'static str {
            "scripted_mock_b"
        }
        fn answer_with_context(
            &self,
            _: &str,
            _: Option<&botbook_core::SessionContext>,
        ) -> botbook_core::Result<String> {
            Err(Error::DriverUnavailable)
        }
        fn turn_with_tools(
            &self,
            _: &str,
            _: Option<&botbook_core::SessionContext>,
            _: Option<&botbook_core::OrganizationContext>,
            tool_access: botbook_core::TaskToolAccess,
            observations: &[ToolObservation],
        ) -> botbook_core::Result<AgentTurn> {
            if tool_access != botbook_core::TaskToolAccess::BusRecipient {
                return Err(Error::Forbidden);
            }
            if observations.is_empty() {
                return Ok(AgentTurn::ToolCall {
                    call: TaskToolCall::ReadArtifact {
                        sha256: self.sha256.clone(),
                    },
                    usage: None,
                });
            }
            let TaskToolResult::ArtifactRead { bytes, sha256 } = &observations[0].result else {
                return Err(Error::InvalidInput);
            };
            if sha256 != &self.sha256 || bytes != b"end-to-end handoff" {
                return Err(Error::InvalidInput);
            }
            Ok(AgentTurn::Complete(DriverResponse::unmeasured(
                json!({"ok":true,"sha256":sha256,"bytes":bytes.len()}).to_string(),
            )))
        }
    }

    struct ScriptedQuestion;
    impl AgentDriver for ScriptedQuestion {
        fn name(&self) -> &'static str {
            "scripted_mock_question"
        }
        fn answer_with_context(
            &self,
            _: &str,
            _: Option<&botbook_core::SessionContext>,
        ) -> botbook_core::Result<String> {
            Err(Error::DriverUnavailable)
        }
        fn turn_with_tools(
            &self,
            _: &str,
            _: Option<&botbook_core::SessionContext>,
            _: Option<&botbook_core::OrganizationContext>,
            access: botbook_core::TaskToolAccess,
            observations: &[ToolObservation],
        ) -> botbook_core::Result<AgentTurn> {
            if observations.iter().any(|observation| {
                matches!(observation.result, TaskToolResult::QuestionFinished { .. })
            }) {
                return Ok(AgentTurn::Complete(DriverResponse::unmeasured(
                    "The answer has been received.".into(),
                )));
            }
            if observations.iter().any(|observation| {
                matches!(observation.result, TaskToolResult::QuestionQueued { .. })
            }) {
                return Ok(AgentTurn::Complete(DriverResponse::unmeasured(
                    "Waiting for a human answer.".into(),
                )));
            }
            if access != botbook_core::TaskToolAccess::CollaborationOwner {
                return Err(Error::Forbidden);
            }
            Ok(AgentTurn::ToolCall {
                call: TaskToolCall::AskQuestion {
                    idempotency_key: "decision-1".into(),
                    spec: botbook_core::ChatQuestionSpec {
                        prompt: "Proceed with this deployment?".into(),
                        kind: botbook_core::ChatQuestionKind::Boolean,
                        choices: Vec::new(),
                        ttl_seconds: 30,
                    },
                },
                usage: None,
            })
        }
    }

    fn setup_room(org: &mut OrgStore, actor: &botbook_core::Principal) -> (Uuid, Uuid, Uuid) {
        let sender_agent = org.agents(actor).unwrap()[0].id;
        let profile = org
            .create_profile(actor, "scripted-b", DriverKind::Mock, false)
            .unwrap();
        let recipient_agent = org
            .create_agent(actor, "scripted-b", profile.id)
            .unwrap()
            .id;
        let room = org
            .create_group_room(actor, "tool-room", &[sender_agent, recipient_agent])
            .unwrap();
        let mut policy = org.proactive_collaboration_policy(actor).unwrap();
        policy.enabled = true;
        policy.interval_seconds = 3600;
        policy.cooldown_seconds = 3600;
        policy.max_turns = 4;
        policy.max_tasks_per_hour = 16;
        org.set_proactive_collaboration_policy(actor, &policy)
            .unwrap();
        org.post_human_message(actor, room.id, "tool-root-a", "A task", None)
            .unwrap();
        assert!(org.dispatch_collaboration(None).unwrap() >= 1);
        (sender_agent, recipient_agent, room.id)
    }

    #[test]
    fn daemon_mock_task_hands_artifact_to_next_queue_claim_and_persists_response() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "tool test org",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        assert_eq!(actor.role, Role::Owner);
        assert_eq!(actor.scope, Scope::Admin);
        let (sender_agent, configured_recipient, _) = setup_room(&mut org, &actor);

        let claimed_a = org.claim().unwrap().unwrap();
        assert!(claimed_a.input.contains("A task"));
        let task_a = claimed_a.id;
        let recipient_agent = if claimed_a.agent_id == configured_recipient {
            sender_agent
        } else {
            configured_recipient
        };
        let mut organization = org.organization_context_for_task(task_a).unwrap();
        organization.collaboration = org.collaboration_context_for_task(task_a).unwrap();
        let response_a = run_task_tool_loop(
            &mut org,
            task_a,
            &ScriptedA {
                recipient: recipient_agent,
            },
            &claimed_a.input,
            None,
            &organization,
        )
        .unwrap();
        assert!(matches!(response_a, super::TaskRunOutcome::WaitingForBus));
        assert_eq!(org.task(&actor, task_a).unwrap().state, "waiting_bus");
        let waiting = org
            .list_tasks(&actor, None, Some(TaskStateFilter::WaitingBus), 100)
            .unwrap();
        assert!(waiting.tasks.iter().any(|task| task.id == task_a));
        let queued = org
            .list_tasks(&actor, None, Some(TaskStateFilter::Queued), 100)
            .unwrap();
        assert!(!queued.tasks.iter().any(|task| task.id == task_a));

        let created_request = org
            .agent_bus_request(&actor, task_a, "scripted-request-1")
            .unwrap();
        let request_id = created_request.id;
        drop(org);
        let mut org = store.open(org_id).unwrap();
        org.recover().unwrap();
        let after_a_restart = org
            .agent_bus_request(&actor, task_a, "scripted-request-1")
            .unwrap();
        assert_eq!(after_a_restart.id, request_id);

        let claimed_b = loop {
            let next = org.claim().unwrap().unwrap();
            if next.input.contains("Inter-agent request payload") {
                break next;
            }
            if !org
                .complete_collaboration_task(next.id, "bounded unrelated task")
                .unwrap()
            {
                org.complete(next.id, "bounded unrelated task").unwrap();
            }
        };
        let bus_request = org
            .agent_bus_request(&actor, task_a, "scripted-request-1")
            .unwrap();
        assert_eq!(bus_request.task_id, claimed_b.id);
        let payload = claimed_b.input.split_once('\n').unwrap().1;
        let envelope: serde_json::Value = serde_json::from_str(payload).unwrap();
        let sha256 = envelope["request"]["artifact_sha256"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut organization = org.organization_context_for_task(claimed_b.id).unwrap();
        organization.collaboration = org.collaboration_context_for_task(claimed_b.id).unwrap();
        let response_b = run_task_tool_loop(
            &mut org,
            claimed_b.id,
            &ScriptedB { sha256 },
            &claimed_b.input,
            None,
            &organization,
        )
        .unwrap();
        let super::TaskRunOutcome::Complete(response_b) = response_b else {
            panic!("recipient should complete without another bus request");
        };
        if !org
            .complete_collaboration_task(claimed_b.id, &response_b.answer)
            .unwrap()
        {
            org.complete(claimed_b.id, &response_b.answer).unwrap();
        }
        let stored = org
            .agent_bus_request(&actor, task_a, "scripted-request-1")
            .unwrap();
        assert_eq!(stored.response.as_ref().unwrap()["ok"], true);
        assert_eq!(stored.id, request_id);

        drop(org);
        let mut org = store.open(org_id).unwrap();
        org.recover().unwrap();
        let response_after_restart = org
            .agent_bus_request(&actor, task_a, "scripted-request-1")
            .unwrap();
        assert_eq!(response_after_restart.id, request_id);
        assert_eq!(response_after_restart.response.unwrap()["ok"], true);

        let claimed_a_again = org.claim().unwrap().unwrap();
        assert_eq!(claimed_a_again.id, task_a);
        let mut organization = org.organization_context_for_task(task_a).unwrap();
        organization.collaboration = org.collaboration_context_for_task(task_a).unwrap();
        let resumed_a = run_task_tool_loop(
            &mut org,
            task_a,
            &ScriptedA {
                recipient: recipient_agent,
            },
            &claimed_a_again.input,
            None,
            &organization,
        )
        .unwrap();
        let super::TaskRunOutcome::Complete(resumed_a) = resumed_a else {
            panic!("sender should complete after replaying the response");
        };
        assert_eq!(org.task_tool_history(task_a).unwrap().len(), 3);
        assert!(
            org.complete_collaboration_task(task_a, &resumed_a.answer)
                .unwrap()
        );

        drop(org);
        let mut reopened = store.open(org_id).unwrap();
        reopened.recover().unwrap();
        let after_restart = reopened
            .agent_bus_request(&actor, task_a, "scripted-request-1")
            .unwrap();
        assert_eq!(after_restart.id, request_id);
        assert_eq!(after_restart.task_id, claimed_b.id);
        assert_eq!(after_restart.response.unwrap()["ok"], true);
    }

    #[test]
    fn task_question_wait_answer_and_restart_resume_the_same_task() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "question tool test org",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (_, _, room_id) = setup_room(&mut org, &actor);
        let claimed = org.claim().unwrap().unwrap();
        let task_id = claimed.id;
        let mut organization = org.organization_context_for_task(task_id).unwrap();
        organization.collaboration = org.collaboration_context_for_task(task_id).unwrap();
        let outcome = run_task_tool_loop(
            &mut org,
            task_id,
            &ScriptedQuestion,
            &claimed.input,
            None,
            &organization,
        )
        .unwrap();
        assert!(matches!(outcome, super::TaskRunOutcome::WaitingForQuestion));
        assert_eq!(org.task(&actor, task_id).unwrap().state, "waiting_question");
        assert!(
            org.list_tasks(&actor, None, Some(TaskStateFilter::WaitingQuestion), 100)
                .unwrap()
                .tasks
                .iter()
                .any(|task| task.id == task_id)
        );
        let question = org.chat_questions(&actor, room_id, None, 10).unwrap();
        let question = question
            .questions
            .into_iter()
            .find(|question| question.created_by == actor.user_id)
            .expect("task tool should publish one question to the room");
        let question_id = question.id;
        drop(org);

        let mut org = store.open(org_id).unwrap();
        org.recover().unwrap();
        for _ in 0..16 {
            let Some(other) = org.claim().unwrap() else {
                break;
            };
            assert_ne!(
                other.id, task_id,
                "open question must keep its task unclaimable"
            );
            if !org
                .complete_collaboration_task(other.id, "unrelated queued task")
                .unwrap()
            {
                org.complete(other.id, "unrelated queued task").unwrap();
            }
        }
        assert_eq!(org.task(&actor, task_id).unwrap().state, "waiting_question");
        let answered = org
            .answer_chat_question(
                &actor,
                question_id,
                "human-answer-1",
                botbook_core::ChatQuestionAnswer::Boolean { value: true },
            )
            .unwrap();
        assert_eq!(answered.status, botbook_core::ChatQuestionStatus::Answered);
        let resumed = org.claim().unwrap().unwrap();
        assert_eq!(resumed.id, task_id);
        let mut organization = org.organization_context_for_task(task_id).unwrap();
        organization.collaboration = org.collaboration_context_for_task(task_id).unwrap();
        let outcome = run_task_tool_loop(
            &mut org,
            task_id,
            &ScriptedQuestion,
            &resumed.input,
            None,
            &organization,
        )
        .unwrap();
        let super::TaskRunOutcome::Complete(response) = outcome else {
            panic!("answered question should resume the original task");
        };
        assert_eq!(response.answer, "The answer has been received.");
        assert!(
            org.complete_collaboration_task(task_id, &response.answer)
                .unwrap()
        );
        assert!(org.verify_audit().unwrap() >= 10);
    }

    #[test]
    fn signed_webhook_task_persists_result_in_bound_room_after_restart() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "webhook result test org",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let room = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| {
                room.kind == botbook_core::collaboration::CollaborationRoomKind::Organization
            })
            .unwrap()
            .id;
        let agent = org.agents(&actor).unwrap()[0].id;
        let secret = "daemon fixture webhook secret with sufficient entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &botbook_store::InboundWebhookSetup {
                    name: "durable-result",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let event_id = "daemon-result-1";
        let body = br#"{"text":"untrusted report payload"}"#;
        let signature = signed_webhook(secret, &timestamp, event_id, body);
        let accepted = org
            .accept_inbound_webhook(config.id, &timestamp, event_id, &signature, body)
            .unwrap();
        assert!(!accepted.duplicate);
        let replay = org
            .accept_inbound_webhook(config.id, &timestamp, event_id, &signature, body)
            .unwrap();
        assert!(replay.duplicate);
        assert_eq!(replay.task_id, accepted.task_id);
        assert_eq!(replay.message_id, accepted.message_id);

        let queued = org.task(&actor, accepted.task_id).unwrap();
        assert_eq!(queued.agent_id, agent, "routing is fixed by webhook config");
        if queued.state == "awaiting_approval" {
            org.approve(&actor, queued.id).unwrap();
        }
        let claimed = org.claim().unwrap().unwrap();
        assert_eq!(claimed.id, accepted.task_id);
        assert_eq!(claimed.agent_id, agent);
        let mut context = org.organization_context_for_task(claimed.id).unwrap();
        context.collaboration = org.collaboration_context_for_task(claimed.id).unwrap();
        let outcome = run_task_tool_loop(
            &mut org,
            claimed.id,
            &WebhookResultDriver,
            &claimed.input,
            None,
            &context,
        )
        .unwrap();
        let super::TaskRunOutcome::Complete(response) = outcome else {
            panic!("signed webhook task should complete in the deterministic driver");
        };
        assert_eq!(response.answer, "Stored webhook result");
        assert!(
            org.complete_collaboration_task(claimed.id, &response.answer)
                .unwrap()
        );

        let completed = org.task(&actor, accepted.task_id).unwrap();
        assert_eq!(completed.state, "completed");
        assert_eq!(completed.output.as_deref(), Some("Stored webhook result"));
        let page = org.room_messages(&actor, room, None, 10).unwrap();
        assert_eq!(page.messages.len(), 2);
        assert!(page.messages.iter().any(|message| {
            message.id == accepted.message_id && message.content == "untrusted report payload"
        }));
        assert!(page.messages.iter().any(|message| {
            message.content == "Stored webhook result"
                && message.root_message_id == accepted.message_id
                && message.room_id == room
        }));
        let events = org.events(&actor, accepted.task_id, 0).unwrap();
        assert!(events.iter().any(|event| event.kind == "answer"));
        assert!(events.iter().any(|event| event.kind == "completed"));
        org.verify_audit().unwrap();

        drop(org);
        let mut reopened = store.open(org_id).unwrap();
        reopened.recover().unwrap();
        let actor = reopened.authenticate(&token).unwrap();
        assert_eq!(
            reopened
                .task(&actor, accepted.task_id)
                .unwrap()
                .output
                .as_deref(),
            Some("Stored webhook result")
        );
        let after_restart = reopened.room_messages(&actor, room, None, 10).unwrap();
        assert_eq!(after_restart.messages.len(), 2);
        let replay_after_restart = reopened
            .accept_inbound_webhook(config.id, &timestamp, event_id, &signature, body)
            .unwrap();
        assert!(replay_after_restart.duplicate);
        assert_eq!(replay_after_restart.task_id, accepted.task_id);
    }
}
