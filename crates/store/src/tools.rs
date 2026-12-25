//! Fixed, task-scoped host tools. The model supplies only typed arguments;
//! organization, actor, and task authority are derived from persisted state.
use crate::{OrgStore, bus, collaboration, now, storage, validate_actor};
use botbook_core::{
    ChatQuestionAnswer, ChatQuestionStatus, Error, Principal, Result, TaskToolAccess, TaskToolCall,
    TaskToolResult, Uuid,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

const MAX_TOOL_CALL_JSON_BYTES: usize = 256 * 1024;
const MAX_TOOL_RESULT_JSON_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskToolCheckpoint {
    pub call: TaskToolCall,
    pub result: Option<TaskToolResult>,
}

/// Tool payloads and returned artifact content are capped independently from
/// the larger administrative artifact API.
/// Keep JSON-encoded byte arrays below the persistent call/result limits and
/// match the OpenAI-compatible adapter's argument bound.
pub const MAX_TASK_TOOL_ARTIFACT_BYTES: usize = 32 * 1024;

impl OrgStore {
    /// Returns only a schema-selection hint derived from live task provenance.
    /// Store operations re-derive and enforce their own authority.
    pub fn task_tool_access(&self, task_id: Uuid) -> Result<TaskToolAccess> {
        if self.task_is_untrusted(task_id)? {
            return Ok(TaskToolAccess::None);
        }
        let recognized: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id WHERE d.task_id=?1) OR EXISTS(SELECT 1 FROM agent_bus_requests WHERE task_id=?1)",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !recognized {
            return Ok(TaskToolAccess::None);
        }
        self.task_tool_actor(task_id).map(|(_, access)| access)
    }

    /// Persist a typed call intent before executing it. Retrying the same task
    /// sequence returns its durable result, or the same intent if interrupted.
    pub fn begin_task_tool_call(
        &mut self,
        task_id: Uuid,
        sequence: usize,
        call: &TaskToolCall,
    ) -> Result<Option<TaskToolResult>> {
        if sequence >= botbook_core::MAX_TASK_TOOL_CALLS {
            return Err(Error::RateLimited);
        }
        let (actor, access) = self.task_tool_actor(task_id)?;
        if !self.tool_allowed_for_task(task_id, access, call)? {
            return Err(Error::Forbidden);
        }
        let encoded = serde_json::to_vec(call).map_err(storage)?;
        if encoded.len() > MAX_TOOL_CALL_JSON_BYTES {
            return Err(Error::InvalidInput);
        }
        let encoded = String::from_utf8(encoded).map_err(storage)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        let running: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND state='running')",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !running {
            return Err(Error::Conflict);
        }
        let existing: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT call_json,result_json FROM task_tool_calls WHERE task_id=?1 AND sequence=?2",
                params![task_id.to_string(), sequence as i64],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((old_call, result)) = existing {
            if old_call != encoded {
                return Err(Error::Conflict);
            }
            let result = result
                .map(|value| serde_json::from_str(&value).map_err(storage))
                .transpose()?;
            tx.commit().map_err(storage)?;
            return Ok(result);
        }
        if (access == TaskToolAccess::CollaborationAwaitingQuestion
            && matches!(call, TaskToolCall::AskQuestion { .. }))
            || (access == TaskToolAccess::CollaborationAwaitingBus
                && matches!(call, TaskToolCall::SendRequest { .. }))
        {
            return Err(Error::Forbidden);
        }
        let expected: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM task_tool_calls WHERE task_id=?1",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if expected != sequence as i64 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "INSERT INTO task_tool_calls(task_id,sequence,call_json,created_at) VALUES(?1,?2,?3,?4)",
            params![task_id.to_string(), sequence as i64, encoded, crate::now()?],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(None)
    }

    /// Store the bounded result for a previously committed tool intent.
    pub fn finish_task_tool_call(
        &mut self,
        task_id: Uuid,
        sequence: usize,
        result: &TaskToolResult,
    ) -> Result<()> {
        let (actor, _) = self.task_tool_actor(task_id)?;
        let encoded = serde_json::to_vec(result).map_err(storage)?;
        if encoded.len() > MAX_TOOL_RESULT_JSON_BYTES {
            return Err(Error::InvalidInput);
        }
        let encoded = String::from_utf8(encoded).map_err(storage)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        let previous: Option<Option<String>> = tx
            .query_row(
                "SELECT result_json FROM task_tool_calls WHERE task_id=?1 AND sequence=?2",
                params![task_id.to_string(), sequence as i64],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        match previous {
            None => return Err(Error::NotFound),
            Some(Some(old)) if old == encoded => return tx.commit().map_err(storage),
            Some(Some(_)) => return Err(Error::Conflict),
            Some(None) => {}
        }
        if tx.execute(
            "UPDATE task_tool_calls SET result_json=?1 WHERE task_id=?2 AND sequence=?3 AND result_json IS NULL",
            params![encoded, task_id.to_string(), sequence as i64],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        tx.commit().map_err(storage)
    }

    /// Read ordered, bounded tool history for a running task. A terminal bus
    /// result replaces its original queued observation for safe model replay.
    pub fn task_tool_history(&self, task_id: Uuid) -> Result<Vec<TaskToolCheckpoint>> {
        if self.task_tool_access(task_id)? == TaskToolAccess::None {
            return Ok(Vec::new());
        }
        let (actor, _) = self.task_tool_actor(task_id)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, &actor)?;
        let mut history = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT call_json,result_json FROM task_tool_calls WHERE task_id=?1 ORDER BY sequence")
                .map_err(storage)?;
            let rows = stmt
                .query_map([task_id.to_string()], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
                })
                .map_err(storage)?;
            for row in rows {
                let (call, result) = row.map_err(storage)?;
                let call: TaskToolCall = serde_json::from_str(&call).map_err(storage)?;
                let mut result: Option<TaskToolResult> = result
                    .map(|value| serde_json::from_str(&value).map_err(storage))
                    .transpose()?;
                if let (
                    TaskToolCall::SendRequest {
                        idempotency_key, ..
                    },
                    Some(TaskToolResult::RequestQueued { .. }),
                ) = (&call, &result)
                {
                    let terminal: Option<(String, Option<String>)> = tx
                        .query_row(
                            "SELECT state,response_json FROM agent_bus_requests WHERE sender_task_id=?1 AND idempotency_key=?2 AND state IN ('completed','failed','expired')",
                            params![task_id.to_string(), idempotency_key],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .optional()
                        .map_err(storage)?;
                    if let Some((state, response)) = terminal {
                        result = Some(TaskToolResult::RequestFinished {
                            state,
                            response: response
                                .map(|value| serde_json::from_str(&value).map_err(storage))
                                .transpose()?,
                        });
                    }
                }
                if let (
                    TaskToolCall::AskQuestion { .. },
                    Some(TaskToolResult::QuestionQueued { question_id, .. }),
                ) = (&call, &result)
                {
                    let provenance: Option<(i64, Option<String>, String, String, String)> = tx
                        .query_row(
                            "SELECT q.expires_at,q.answer_json,l.room_id,l.agent_id,l.authorization_token_id FROM collaboration_chat_questions q JOIN task_chat_questions l ON l.question_id=q.id JOIN collaboration_dispatch d ON d.task_id=l.task_id WHERE q.id=?1 AND l.task_id=?2 AND l.room_id=d.room_id AND l.agent_id=d.agent_id AND l.authorization_token_id=d.authorization_token_id",
                            params![question_id.to_string(), task_id.to_string()],
                            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
                        )
                        .optional()
                        .map_err(storage)?;
                    let Some((expires_at, answer_json, _, _, _)) = provenance else {
                        return Err(Error::Forbidden);
                    };
                    let answer = answer_json
                        .map(|value| {
                            serde_json::from_str::<ChatQuestionAnswer>(&value).map_err(storage)
                        })
                        .transpose()?;
                    let status = if answer.is_some() {
                        Some(ChatQuestionStatus::Answered)
                    } else if expires_at <= now()? {
                        Some(ChatQuestionStatus::Expired)
                    } else {
                        None
                    };
                    if let Some(status) = status {
                        result = Some(TaskToolResult::QuestionFinished { status, answer });
                    }
                }
                history.push(TaskToolCheckpoint { call, result });
            }
        }
        tx.commit().map_err(storage)?;
        Ok(history)
    }

    /// Suspend the same sender task without occupying the single queue worker.
    pub fn suspend_for_bus_response(
        &mut self,
        sender_task: Uuid,
        recipient_task: Uuid,
    ) -> Result<()> {
        let (_, access) = self.task_tool_actor(sender_task)?;
        if !matches!(
            access,
            TaskToolAccess::CollaborationOwner | TaskToolAccess::CollaborationAwaitingBus
        ) {
            return Err(Error::Forbidden);
        }
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let token: String = tx
            .query_row(
                "SELECT d.authorization_token_id FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id JOIN tasks t ON t.id=d.task_id WHERE d.task_id=?1 AND t.state='running'",
                [sender_task.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        let _actor = current_tool_actor(&tx, &token)?;
        collaboration::authorize_collaboration_task(&tx, sender_task)?;
        let request: Option<(String, String)> = tx
            .query_row(
                "SELECT id,state FROM agent_bus_requests WHERE sender_task_id=?1 AND task_id=?2",
                params![sender_task.to_string(), recipient_task.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((request_id, state)) = request else {
            return Err(Error::NotFound);
        };
        if !matches!(
            state.as_str(),
            "queued" | "awaiting_approval" | "delivering"
        ) {
            return Err(Error::Conflict);
        }
        let matching_request: bool = {
            let mut stmt = tx
                .prepare("SELECT call_json,result_json FROM task_tool_calls WHERE task_id=?1")
                .map_err(storage)?;
            let rows = stmt
                .query_map([sender_task.to_string()], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
                })
                .map_err(storage)?;
            let mut matched = false;
            for row in rows {
                let (call, result) = row.map_err(storage)?;
                let call: TaskToolCall = serde_json::from_str(&call).map_err(storage)?;
                let result: Option<TaskToolResult> = result
                    .map(|json| serde_json::from_str(&json).map_err(storage))
                    .transpose()?;
                if matches!(
                    (call, result),
                    (
                        TaskToolCall::SendRequest { .. },
                        Some(TaskToolResult::RequestQueued { recipient_task_id: result_task })
                    ) if result_task == recipient_task
                ) {
                    matched = true;
                    break;
                }
            }
            matched
        };
        if !matching_request {
            return Err(Error::Forbidden);
        }
        tx.execute(
            "INSERT INTO agent_bus_suspensions(task_id,request_id,created_at) VALUES(?1,?2,?3) ON CONFLICT(task_id) DO NOTHING",
            params![sender_task.to_string(), request_id, crate::now()?],
        )
        .map_err(storage)?;
        let saved_request: String = tx
            .query_row(
                "SELECT request_id FROM agent_bus_suspensions WHERE task_id=?1",
                [sender_task.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if saved_request != request_id {
            return Err(Error::Conflict);
        }
        if tx.execute(
            "UPDATE tasks SET state='queued',not_before=9223372036854775807 WHERE id=?1 AND state='running'",
            [sender_task.to_string()],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        crate::audit(
            &tx,
            "daemon",
            "agent_bus.sender_waiting",
            &sender_task.to_string(),
        )?;
        crate::usage::finish(&tx, sender_task, "deferred")?;
        crate::event(&tx, sender_task, "waiting", "agent_bus_response")?;
        tx.commit().map_err(storage)
    }

    /// Suspend the same task until its linked room question is answered or expires.
    /// Returns false when a terminal answer raced with the model's final turn.
    pub fn suspend_for_chat_question(
        &mut self,
        task_id: Uuid,
        question_id: Uuid,
        observed_usage: Option<botbook_core::usage::TokenUsage>,
    ) -> Result<bool> {
        let (actor, access) = self.task_tool_actor(task_id)?;
        if !matches!(
            access,
            TaskToolAccess::CollaborationOwner | TaskToolAccess::CollaborationAwaitingQuestion
        ) {
            return Err(Error::Forbidden);
        }
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        let provenance: Option<(String, i64, Option<String>)> = tx
            .query_row(
                "SELECT l.authorization_token_id,q.expires_at,q.answer_json FROM task_chat_questions l JOIN collaboration_chat_questions q ON q.id=l.question_id JOIN tasks t ON t.id=l.task_id WHERE l.task_id=?1 AND l.question_id=?2 AND t.state='running'",
                params![task_id.to_string(), question_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((token, expires_at, answer)) = provenance else {
            return Err(Error::Forbidden);
        };
        if token != actor.token_id.to_string() {
            return Err(Error::Forbidden);
        }
        crate::collaboration::authorize_collaboration_task(&tx, task_id)?;
        if answer.is_some() || expires_at <= now()? {
            tx.commit().map_err(storage)?;
            return Ok(false);
        }
        if let Some(tokens) = observed_usage {
            crate::usage::record_task_tokens(&tx, task_id, tokens)?;
        }
        tx.execute(
            "INSERT INTO task_chat_question_suspensions(task_id,question_id,created_at) VALUES(?1,?2,?3) ON CONFLICT(task_id) DO NOTHING",
            params![task_id.to_string(), question_id.to_string(), now()?],
        )
        .map_err(storage)?;
        let saved: String = tx
            .query_row(
                "SELECT question_id FROM task_chat_question_suspensions WHERE task_id=?1",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if saved != question_id.to_string() {
            return Err(Error::Conflict);
        }
        if tx.execute(
            "UPDATE tasks SET state='queued',not_before=9223372036854775807,wake_reason='' WHERE id=?1 AND state='running'",
            [task_id.to_string()],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        crate::audit(
            &tx,
            "daemon",
            "collaboration.question_task_waiting",
            &question_id.to_string(),
        )?;
        crate::usage::finish(&tx, task_id, "deferred")?;
        crate::event(&tx, task_id, "waiting", "collaboration_question")?;
        tx.commit().map_err(storage)?;
        Ok(true)
    }

    /// Dispatch one typed operation for the currently running task.
    ///
    /// The runtime supplies `task_id`; the model cannot select a task or actor.
    /// Every operation re-derives live authority from the task's durable
    /// collaboration provenance, then delegates to the store's normal ACL and
    /// audit checked APIs. Bus recipient tasks may read granted artifacts but
    /// cannot enqueue another request, which bounds request chains.
    pub fn execute_task_tool(
        &mut self,
        task_id: Uuid,
        call: TaskToolCall,
    ) -> Result<TaskToolResult> {
        let (actor, access) = self.task_tool_actor(task_id)?;
        if !self.tool_allowed_for_task(task_id, access, &call)? {
            return Err(Error::Forbidden);
        }
        match call {
            TaskToolCall::PublishArtifact { bytes } => {
                if bytes.len() > MAX_TASK_TOOL_ARTIFACT_BYTES {
                    return Err(Error::InvalidInput);
                }
                let artifact = self.put_artifact(&actor, &bytes)?;
                Ok(TaskToolResult::ArtifactPublished {
                    sha256: artifact.sha256,
                    size_bytes: artifact.size_bytes,
                })
            }
            TaskToolCall::SendRequest {
                recipient_agent_id,
                idempotency_key,
                request,
                ttl_seconds,
            } => {
                let same_request: bool = self.conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_bus_requests WHERE sender_task_id=?1 AND idempotency_key=?2)",
                    params![task_id.to_string(), idempotency_key],
                    |row| row.get(0),
                ).map_err(storage)?;
                let existing: bool = self
                    .conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM agent_bus_requests WHERE sender_task_id=?1)",
                        [task_id.to_string()],
                        |row| row.get(0),
                    )
                    .map_err(storage)?;
                if existing && !same_request {
                    return Err(Error::RateLimited);
                }
                let request = self.send_agent_request(
                    &actor,
                    task_id,
                    recipient_agent_id,
                    &idempotency_key,
                    &request,
                    ttl_seconds,
                )?;
                Ok(TaskToolResult::RequestQueued {
                    recipient_task_id: request.task_id,
                })
            }
            TaskToolCall::CreateAgent { name } => self.create_delegated_agent(task_id, &name),
            TaskToolCall::RemoveAgent { agent_id } => {
                self.remove_delegated_agent(task_id, agent_id)
            }
            TaskToolCall::GrantArtifact {
                recipient_task_id,
                sha256,
            } => {
                let transfer =
                    self.grant_artifact_to_task(&actor, task_id, recipient_task_id, &sha256)?;
                Ok(TaskToolResult::ArtifactGranted {
                    recipient_task_id: transfer.recipient_task_id,
                    sha256: transfer.artifact.sha256,
                    size_bytes: transfer.artifact.size_bytes,
                })
            }
            TaskToolCall::ReadArtifact { sha256 } => {
                let bytes = self.read_artifact_for_task(&actor, task_id, &sha256)?;
                if bytes.len() > MAX_TASK_TOOL_ARTIFACT_BYTES {
                    return Err(Error::InvalidInput);
                }
                Ok(TaskToolResult::ArtifactRead { sha256, bytes })
            }
            TaskToolCall::SubmitResult { collection, value } => {
                self.submit_task_result(task_id, &collection, &value)
            }
            TaskToolCall::AskQuestion {
                idempotency_key,
                spec,
            } => {
                let question = self.create_task_chat_question(task_id, &idempotency_key, &spec)?;
                Ok(TaskToolResult::QuestionQueued {
                    question_id: question.id,
                    expires_at: question.expires_at,
                })
            }
            TaskToolCall::RequestScheduledTrigger {
                idempotency_key,
                interval_seconds,
                max_runs_per_hour,
                prompt,
            } => self.request_scheduled_trigger_from_task(
                task_id,
                &idempotency_key,
                interval_seconds,
                max_runs_per_hour,
                &prompt,
            ),
        }
    }

    fn create_delegated_agent(&mut self, task_id: Uuid, name: &str) -> Result<TaskToolResult> {
        let (actor, _) = self.task_tool_actor(task_id)?;
        if name.trim().is_empty() || name.len() > 200 || name.chars().any(char::is_control) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        collaboration::authorize_collaboration_task(&tx, task_id)?;
        let row: Option<(String,String,String)> = tx.query_row("SELECT t.agent_id,t.profile_id,d.room_id FROM tasks t JOIN collaboration_dispatch d ON d.task_id=t.id JOIN collaboration_message_owners o ON o.task_id=t.id WHERE t.id=?1 AND t.state='running'",[task_id.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(storage)?;
        let Some((lead, profile, room)) = row else {
            return Err(Error::Forbidden);
        };
        let allowed: Option<(u8, i64, String, String)> = tx
            .query_row(
                "SELECT p.max_children,(SELECT COUNT(*) FROM lead_delegation_children c WHERE c.lead_agent_id=p.lead_agent_id AND c.active=1 AND c.child_agent_id NOT IN (SELECT agent_id FROM removed_agents)),p.updated_by,p.authorization_token_id FROM lead_delegation_permissions p JOIN users u ON u.id=p.updated_by WHERE p.lead_agent_id=?1 AND p.allow_create=1 AND u.role IN('owner','admin')",
                [lead.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((max, count, grant_user, grant_token)) = allowed else {
            return Err(Error::Forbidden);
        };
        validate_lead_delegation_grant(&tx, &grant_user, &grant_token)?;
        let existing_child: Option<String> = tx
            .query_row(
                "SELECT c.child_agent_id FROM lead_delegation_children c JOIN agents a ON a.id=c.child_agent_id WHERE c.lead_agent_id=?1 AND c.created_by_task_id=?2 AND a.name=?3 AND c.active=1 AND a.id NOT IN (SELECT agent_id FROM removed_agents)",
                params![lead.as_str(), task_id.to_string(), name.trim()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(existing_id) = existing_child {
            let id = Uuid::parse_str(&existing_id).map_err(storage)?;
            tx.commit().map_err(storage)?;
            return Ok(TaskToolResult::AgentCreated {
                agent_id: id,
                name: name.trim().to_owned(),
            });
        }
        if count >= i64::from(max) {
            return Err(Error::RateLimited);
        }
        if crate::profiles::live_agents(&tx)? >= botbook_core::MAX_ORGANIZATION_AGENTS {
            return Err(Error::RateLimited);
        }
        crate::profiles::release_removed_child_name(&tx, name.trim())?;
        if tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE name=?1)",
                [name.trim()],
                |r| r.get::<_, bool>(0),
            )
            .map_err(storage)?
        {
            return Err(Error::Conflict);
        }
        let id = Uuid::new_v4();
        tx.execute("INSERT INTO agents(id,name,profile_id,default_route_selection) VALUES(?1,?2,?3,'cost_aware')",params![id.to_string(),name.trim(),profile]).map_err(storage)?;
        tx.execute("INSERT INTO lead_delegation_children(lead_agent_id,child_agent_id,created_by_task_id,created_at) VALUES(?1,?2,?3,?4)",params![lead,id.to_string(),task_id.to_string(),crate::now()?]).map_err(storage)?;
        let is_group: bool = tx
            .query_row(
                "SELECT kind='group' FROM collaboration_rooms WHERE id=?1",
                [room.as_str()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if is_group {
            tx.execute(
                "INSERT INTO collaboration_room_members(room_id,agent_id) VALUES(?1,?2)",
                params![room, id.to_string()],
            )
            .map_err(storage)?;
        }
        crate::audit(
            &tx,
            &actor.user_id.to_string(),
            "collaboration.agent_created_by_lead",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(TaskToolResult::AgentCreated {
            agent_id: id,
            name: name.trim().to_owned(),
        })
    }

    fn remove_delegated_agent(&mut self, task_id: Uuid, child: Uuid) -> Result<TaskToolResult> {
        let (actor, _) = self.task_tool_actor(task_id)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        collaboration::authorize_collaboration_task(&tx, task_id)?;
        let lead:Option<String>=tx.query_row("SELECT t.agent_id FROM tasks t JOIN collaboration_dispatch d ON d.task_id=t.id JOIN collaboration_message_owners o ON o.task_id=t.id WHERE t.id=?1 AND t.state='running'",[task_id.to_string()],|r|r.get(0)).optional().map_err(storage)?;
        let Some(lead) = lead else {
            return Err(Error::Forbidden);
        };
        let allowed: Option<(String, String)> = tx
            .query_row(
                "SELECT p.updated_by,p.authorization_token_id FROM lead_delegation_permissions p JOIN users u ON u.id=p.updated_by WHERE p.lead_agent_id=?1 AND p.allow_remove=1 AND u.role IN('owner','admin')",
                [lead.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((grant_user, grant_token)) = allowed else {
            return Err(Error::Forbidden);
        };
        validate_lead_delegation_grant(&tx, &grant_user, &grant_token)?;
        if tx
            .execute(
                "UPDATE lead_delegation_children SET active=0,removed_at=?1 WHERE lead_agent_id=?2 AND child_agent_id=?3 AND active=1",
                params![crate::now()?, lead, child.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            let already_removed: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM lead_delegation_children WHERE lead_agent_id=?1 AND child_agent_id=?2 AND active=0)",
                    params![lead, child.to_string()],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            let remove_call_json =
                serde_json::to_string(&TaskToolCall::RemoveAgent { agent_id: child })
                    .map_err(storage)?;
            let pending_remove_intent: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM task_tool_calls WHERE task_id=?1 AND call_json=?2 AND result_json IS NULL)",
                    params![task_id.to_string(), remove_call_json],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if already_removed && pending_remove_intent {
                tx.commit().map_err(storage)?;
                return Ok(TaskToolResult::AgentRemoved { agent_id: child });
            }
            return Err(Error::Forbidden);
        }
        crate::profiles::retire_name(&tx, &child.to_string())?;
        crate::audit(
            &tx,
            &actor.user_id.to_string(),
            "collaboration.agent_removed_by_lead",
            &child.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(TaskToolResult::AgentRemoved { agent_id: child })
    }

    /// A task started by a webhook or a mailbox rule carries outside text. It may not manage
    /// agents, schedule work or grant artifacts, whatever its owner token could otherwise do.
    fn tool_allowed_for_task(
        &self,
        task_id: Uuid,
        access: TaskToolAccess,
        call: &TaskToolCall,
    ) -> Result<bool> {
        if !tool_allowed(access, call) {
            return Ok(false);
        }
        if !matches!(
            call,
            TaskToolCall::CreateAgent { .. }
                | TaskToolCall::RemoveAgent { .. }
                | TaskToolCall::GrantArtifact { .. }
                | TaskToolCall::RequestScheduledTrigger { .. }
        ) {
            return Ok(true);
        }
        let external: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM inbound_webhook_events WHERE task_id=?1) OR EXISTS(SELECT 1 FROM mailbox_rule_receipts WHERE task_id=?1)",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        Ok(!external)
    }

    pub(super) fn task_tool_actor(&self, task_id: Uuid) -> Result<(Principal, TaskToolAccess)> {
        if self.task_is_untrusted(task_id)? {
            return Err(Error::Forbidden);
        }
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        let owner_provenance: Option<(String, String)> = tx
            .query_row(
                "SELECT d.authorization_token_id,d.task_id FROM collaboration_dispatch d JOIN tasks t ON t.id=d.task_id JOIN collaboration_message_owners o ON o.task_id=d.task_id WHERE d.task_id=?1 AND t.state='running'",
                [task_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((token, source_task)) = owner_provenance {
            let actor = current_tool_actor(&tx, &token)?;
            collaboration::authorize_collaboration_task(
                &tx,
                Uuid::parse_str(&source_task).map_err(storage)?,
            )?;
            let creator_matches: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND state='running' AND created_by=?2)",
                    params![task_id.to_string(), actor.user_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if !creator_matches {
                return Err(Error::Forbidden);
            }
            let resumed: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_bus_suspensions s JOIN agent_bus_requests b ON b.id=s.request_id WHERE s.task_id=?1 AND b.state IN ('completed','failed','expired'))",
                    [task_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            let awaiting_bus: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_bus_requests WHERE sender_task_id=?1 AND state IN ('awaiting_approval','queued','delivering'))",
                    [task_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            let awaiting_question: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM task_chat_questions l JOIN collaboration_chat_questions q ON q.id=l.question_id WHERE l.task_id=?1 AND q.answered_at IS NULL AND q.expires_at>?2)",
                    params![task_id.to_string(), now()?],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            tx.commit().map_err(storage)?;
            return Ok((
                actor,
                if awaiting_question {
                    TaskToolAccess::CollaborationAwaitingQuestion
                } else if resumed {
                    TaskToolAccess::CollaborationContinuation
                } else if awaiting_bus {
                    TaskToolAccess::CollaborationAwaitingBus
                } else {
                    TaskToolAccess::CollaborationOwner
                },
            ));
        }

        let bus_provenance: Option<(String, String, String, String)> = tx
            .query_row(
                "SELECT d.authorization_token_id,b.sender_task_id,b.recipient_agent_id,b.room_id FROM agent_bus_requests b JOIN tasks t ON t.id=b.task_id JOIN collaboration_dispatch d ON d.task_id=b.sender_task_id WHERE b.task_id=?1 AND t.state='running' AND b.state='delivering' AND b.deadline_at>?2 AND t.agent_id=b.recipient_agent_id",
                params![task_id.to_string(), crate::now()?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((token, sender_task, recipient, room)) = bus_provenance else {
            return Err(Error::Forbidden);
        };
        let actor = current_tool_actor(&tx, &token)?;
        if !bus::authorized_bus_request(
            &tx,
            Uuid::parse_str(&sender_task).map_err(storage)?,
            Uuid::parse_str(&recipient).map_err(storage)?,
            Uuid::parse_str(&room).map_err(storage)?,
            task_id,
        )? {
            return Err(Error::Forbidden);
        }
        tx.commit().map_err(storage)?;
        Ok((actor, TaskToolAccess::BusRecipient))
    }
}

fn current_tool_actor(tx: &rusqlite::Transaction<'_>, token: &str) -> Result<Principal> {
    let actor = collaboration::token_actor(tx, Uuid::parse_str(token).map_err(storage)?)?
        .ok_or(Error::Forbidden)?;
    actor.write()?;
    validate_actor(tx, &actor)?;
    Ok(actor)
}

fn validate_lead_delegation_grant(
    tx: &rusqlite::Transaction<'_>,
    grant_user: &str,
    grant_token: &str,
) -> Result<()> {
    let grant_actor =
        collaboration::token_actor(tx, Uuid::parse_str(grant_token).map_err(storage)?)?
            .filter(|current| current.admin().is_ok() && current.user_id.to_string() == grant_user)
            .ok_or(Error::Forbidden)?;
    validate_actor(tx, &grant_actor)
}

pub(super) fn validate_task_question_link(
    tx: &rusqlite::Transaction<'_>,
    question_id: Uuid,
) -> Result<()> {
    let task: Option<(String, String, String, String)> = tx
        .query_row(
            "SELECT l.task_id,l.room_id,l.agent_id,l.authorization_token_id FROM task_chat_questions l JOIN collaboration_dispatch d ON d.task_id=l.task_id JOIN collaboration_message_owners o ON o.task_id=l.task_id JOIN tasks t ON t.id=l.task_id JOIN collaboration_chat_questions q ON q.id=l.question_id WHERE l.question_id=?1 AND l.room_id=d.room_id AND l.agent_id=d.agent_id AND l.authorization_token_id=d.authorization_token_id",
            [question_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((task, _, _, _)) = task else {
        let linked: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM task_chat_questions WHERE question_id=?1)",
                [question_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        return if linked { Err(Error::Conflict) } else { Ok(()) };
    };
    collaboration::authorize_collaboration_task(tx, Uuid::parse_str(&task).map_err(storage)?)
}

fn tool_allowed(access: TaskToolAccess, call: &TaskToolCall) -> bool {
    match access {
        TaskToolAccess::None => false,
        TaskToolAccess::CollaborationOwner => matches!(
            call,
            TaskToolCall::PublishArtifact { .. }
                | TaskToolCall::SendRequest { .. }
                | TaskToolCall::CreateAgent { .. }
                | TaskToolCall::RemoveAgent { .. }
                | TaskToolCall::GrantArtifact { .. }
                | TaskToolCall::SubmitResult { .. }
                | TaskToolCall::AskQuestion { .. }
                | TaskToolCall::RequestScheduledTrigger { .. }
        ),
        TaskToolAccess::CollaborationAwaitingBus => matches!(
            call,
            TaskToolCall::PublishArtifact { .. }
                | TaskToolCall::SendRequest { .. }
                | TaskToolCall::GrantArtifact { .. }
                | TaskToolCall::SubmitResult { .. }
        ),
        TaskToolAccess::CollaborationContinuation => matches!(
            call,
            TaskToolCall::PublishArtifact { .. }
                | TaskToolCall::GrantArtifact { .. }
                | TaskToolCall::SubmitResult { .. }
                | TaskToolCall::AskQuestion { .. }
        ),
        TaskToolAccess::CollaborationAwaitingQuestion => matches!(
            call,
            TaskToolCall::PublishArtifact { .. }
                | TaskToolCall::GrantArtifact { .. }
                | TaskToolCall::SubmitResult { .. }
                | TaskToolCall::AskQuestion { .. }
        ),
        TaskToolAccess::BusRecipient => matches!(
            call,
            TaskToolCall::ReadArtifact { .. } | TaskToolCall::SubmitResult { .. }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webhook_started_tasks_cannot_manage_agents_or_grant_artifacts() {
        let (_dir, store, id, _token) = crate::tests::fixture();
        let db = store.open(id).unwrap();
        let task = Uuid::new_v4();
        let other = Uuid::new_v4();
        let create = TaskToolCall::CreateAgent { name: "x".into() };
        let owner = TaskToolAccess::CollaborationOwner;
        assert!(db.tool_allowed_for_task(task, owner, &create).unwrap());
        db.conn.pragma_update(None, "foreign_keys", false).unwrap();
        let digest = "0".repeat(64);
        db.conn
            .execute(
                "INSERT INTO inbound_webhook_events(webhook_id,event_digest,body_digest,message_id,task_id,accepted_at) VALUES('w',?1,?1,'m',?2,1)",
                params![digest, task.to_string()],
            )
            .unwrap();
        assert!(!db.tool_allowed_for_task(task, owner, &create).unwrap());
        assert!(db.tool_allowed_for_task(other, owner, &create).unwrap());
    }
}
