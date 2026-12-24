//! Bounded, organization-local scheduled agent tasks. No provider calls run here.
use super::{OrgStore, audit, collaboration, now, storage, uuid, validate_actor};
use botbook_core::{
    CreateScheduledAgentTask, Error, Principal, Result, ScheduledAgentTask,
    SetScheduledAgentTaskEnabled, TaskToolAccess, TaskToolCall, TaskToolResult, Uuid,
    collaboration::CollaborationAuthor,
    routing::{AgentRouteConfig, LinkMode, RouteSelection},
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};

const MIN_INTERVAL_SECONDS: u32 = 60;
const MAX_INTERVAL_SECONDS: u32 = 30 * 24 * 60 * 60;
pub(super) const MAX_SCHEDULES: i64 = 64;
pub(super) const SCHEDULE_COUNT_WINDOW_SECONDS: i64 = 30 * 24 * 60 * 60;
const MAX_DUE_PER_TICK: usize = 32;
const TRIGGER_RETENTION_SECONDS: i64 = 90 * 24 * 60 * 60;
type ScheduleRow = (
    String,
    String,
    String,
    String,
    String,
    u32,
    u8,
    bool,
    bool,
    i64,
    i64,
);
type ScheduledTriggerIdentity = (String, String, String, String, u32, u8, String, String);
type ScheduledTaskAuthorizationRow = (
    String,
    String,
    String,
    String,
    bool,
    i64,
    i64,
    String,
    String,
);

fn validate_request(request: &CreateScheduledAgentTask) -> Result<()> {
    if request.room_id.is_nil()
        || request.agent_id.is_nil()
        || request.profile_id.is_nil()
        || !(MIN_INTERVAL_SECONDS..=MAX_INTERVAL_SECONDS).contains(&request.interval_seconds)
        || !(1..=8).contains(&request.max_runs_per_hour)
        || request.prompt.trim().is_empty()
        || request.prompt.len() > 32_768
        || request
            .prompt
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn requested_schedule_id(task_id: Uuid, idempotency_key: &str) -> Uuid {
    let mut digest = Sha256::new();
    digest.update(b"botbook-agent-scheduled-trigger-v1\0");
    digest.update(task_id.as_bytes());
    digest.update((idempotency_key.len() as u64).to_be_bytes());
    digest.update(idempotency_key.as_bytes());
    let hash = digest.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn valid_trigger_key(key: &str) -> Result<()> {
    if key.trim().is_empty() || key.len() > 128 || key.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn schedule(tx: &Transaction<'_>, id: Uuid) -> Result<ScheduledAgentTask> {
    let row: Option<ScheduleRow> = tx
        .query_row(
            "SELECT room_id,agent_id,profile_id,prompt,created_by,interval_seconds,max_runs_per_hour,allow_unknown_budget,enabled,next_run_at,revision FROM scheduled_agent_tasks WHERE id=?1",
            [id.to_string()],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?,row.get(7)?,row.get(8)?,row.get(9)?,row.get(10)?)),
        )
        .optional()
        .map_err(storage)?;
    let (
        room,
        agent,
        profile,
        prompt,
        _created_by,
        interval,
        max_hour,
        allow_unknown,
        enabled,
        next,
        revision,
    ) = row.ok_or(Error::NotFound)?;
    Ok(ScheduledAgentTask {
        id,
        room_id: uuid(room)?,
        agent_id: uuid(agent)?,
        profile_id: uuid(profile)?,
        prompt,
        interval_seconds: interval,
        max_runs_per_hour: max_hour,
        allow_unknown_budget: allow_unknown,
        enabled,
        next_run_at: next,
        revision,
    })
}

pub(super) fn validate_binding(
    tx: &Transaction<'_>,
    actor: &Principal,
    room_id: Uuid,
    agent_id: Uuid,
    profile_id: Uuid,
) -> Result<(Principal, AgentRouteConfig, bool)> {
    collaboration::human_room(tx, actor, room_id)?;
    if !collaboration::member_agent(tx, room_id, agent_id)? {
        return Err(Error::Forbidden);
    }
    let primary: String = tx
        .query_row(
            "SELECT profile_id FROM agents WHERE id=?1",
            [agent_id.to_string()],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    if primary != profile_id.to_string() {
        return Err(Error::InvalidInput);
    }
    let (execution_actor, current_profile, paid) =
        collaboration::execution_authority(tx, agent_id, actor)?.ok_or(Error::Forbidden)?;
    if current_profile != profile_id {
        return Err(Error::Forbidden);
    }
    let mut route = super::routes::snapshot_for_agent(tx, agent_id)?;
    if route.links.is_empty() {
        // An empty stored route means use the agent's current primary profile.
    } else {
        let link = route
            .links
            .iter()
            .find(|link| link.profile_id == profile_id)
            .cloned()
            .ok_or(Error::Forbidden)?;
        if link.mode == LinkMode::Never {
            return Err(Error::Forbidden);
        }
        // A schedule is bound to one profile; route edits cannot silently redirect it.
        route.links = vec![link];
    }
    route.selection = RouteSelection::Fixed;
    Ok((execution_actor, route, paid))
}

impl OrgStore {
    pub fn scheduled_agent_tasks(&self, actor: &Principal) -> Result<Vec<ScheduledAgentTask>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let ids = {
            let mut statement = tx
                .prepare(
                    "SELECT id FROM scheduled_agent_tasks ORDER BY created_at DESC,id LIMIT 64",
                )
                .map_err(storage)?;
            statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let values = ids
            .into_iter()
            .map(|value| schedule(&tx, uuid(value)?))
            .collect::<Result<Vec<_>>>()?;
        tx.commit().map_err(storage)?;
        Ok(values)
    }

    /// Creates a disabled interval schedule. Enabling is a separate audited action.
    pub fn create_scheduled_agent_task(
        &mut self,
        actor: &Principal,
        request: &CreateScheduledAgentTask,
    ) -> Result<ScheduledAgentTask> {
        validate_request(request)?;
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let count: i64 = tx
            .query_row(
                // The cap counts live schedules and recent requests, not every row ever made.
                "SELECT COUNT(*) FROM scheduled_agent_tasks WHERE enabled=1 OR created_at>?1",
                [now()? - SCHEDULE_COUNT_WINDOW_SECONDS],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if count >= MAX_SCHEDULES {
            return Err(Error::InvalidInput);
        }
        let (_, _, paid) = validate_binding(
            &tx,
            actor,
            request.room_id,
            request.agent_id,
            request.profile_id,
        )?;
        if paid && !request.allow_unknown_budget {
            return Err(Error::InvalidInput);
        }
        let created = now()?;
        let first_due = created
            .checked_add(i64::from(request.interval_seconds))
            .ok_or(Error::InvalidInput)?;
        let id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO scheduled_agent_tasks(id,room_id,agent_id,profile_id,created_by,authorization_token_id,prompt,interval_seconds,max_runs_per_hour,allow_unknown_budget,enabled,next_run_at,revision,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0,?11,0,?12)",
            params![id.to_string(),request.room_id.to_string(),request.agent_id.to_string(),request.profile_id.to_string(),actor.user_id.to_string(),actor.token_id.to_string(),request.prompt,request.interval_seconds,request.max_runs_per_hour,request.allow_unknown_budget,first_due,created],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "scheduled_task.created",
            &id.to_string(),
        )?;
        let value = schedule(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Creates an approval-gated trigger request scoped to the running task's own room/agent.
    /// Its deterministic ID makes task-tool replay safe if a process exits after the insert.
    pub fn request_scheduled_trigger_from_task(
        &mut self,
        task_id: Uuid,
        idempotency_key: &str,
        interval_seconds: u32,
        max_runs_per_hour: u8,
        prompt: &str,
    ) -> Result<TaskToolResult> {
        valid_trigger_key(idempotency_key)?;
        let call = TaskToolCall::RequestScheduledTrigger {
            idempotency_key: idempotency_key.to_owned(),
            interval_seconds,
            max_runs_per_hour,
            prompt: prompt.to_owned(),
        };
        let (actor, access) = self.task_tool_actor(task_id)?;
        if access != TaskToolAccess::CollaborationOwner {
            return Err(Error::Forbidden);
        }
        actor.admin()?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        let provenance: Option<(String, String, String, String, String)> = tx
            .query_row(
                "SELECT d.room_id,d.agent_id,t.profile_id,d.authorization_token_id,t.created_by FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id JOIN tasks t ON t.id=d.task_id WHERE d.task_id=?1 AND t.state='running'",
                [task_id.to_string()],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((room, agent, profile, token, creator)) = provenance else {
            return Err(Error::Forbidden);
        };
        if token != actor.token_id.to_string() || creator != actor.user_id.to_string() {
            return Err(Error::Forbidden);
        }
        collaboration::authorize_collaboration_task(&tx, task_id)?;
        let pending: Option<String> = tx
            .query_row(
                "SELECT call_json FROM task_tool_calls WHERE task_id=?1 AND result_json IS NULL ORDER BY sequence DESC LIMIT 1",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        let Some(pending) = pending else {
            return Err(Error::Forbidden);
        };
        let recorded: TaskToolCall = serde_json::from_str(&pending).map_err(storage)?;
        if recorded != call {
            return Err(Error::Conflict);
        }

        let request = CreateScheduledAgentTask {
            room_id: uuid(room)?,
            agent_id: uuid(agent)?,
            profile_id: uuid(profile)?,
            prompt: prompt.to_owned(),
            interval_seconds,
            max_runs_per_hour,
            // An agent cannot grant paid-provider quota consent. An administrator
            // must explicitly provide it when enabling this disabled request.
            allow_unknown_budget: false,
        };
        validate_request(&request)?;
        validate_binding(
            &tx,
            &actor,
            request.room_id,
            request.agent_id,
            request.profile_id,
        )?;
        let schedule_id = requested_schedule_id(task_id, idempotency_key);
        let existing: Option<ScheduledTriggerIdentity> = tx
            .query_row(
                "SELECT room_id,agent_id,profile_id,prompt,interval_seconds,max_runs_per_hour,created_by,authorization_token_id FROM scheduled_agent_tasks WHERE id=?1",
                [schedule_id.to_string()],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?,row.get(7)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some(existing) = existing {
            let expected = (
                request.room_id.to_string(),
                request.agent_id.to_string(),
                request.profile_id.to_string(),
                request.prompt.clone(),
                request.interval_seconds,
                request.max_runs_per_hour,
                actor.user_id.to_string(),
                actor.token_id.to_string(),
            );
            if existing != expected {
                return Err(Error::Conflict);
            }
            let current = schedule(&tx, schedule_id)?;
            tx.commit().map_err(storage)?;
            return Ok(TaskToolResult::ScheduledTriggerRequested {
                schedule_id,
                revision: current.revision,
                enabled: current.enabled,
            });
        }

        let count: i64 = tx
            .query_row(
                // The cap counts live schedules and recent requests, not every row ever made.
                "SELECT COUNT(*) FROM scheduled_agent_tasks WHERE enabled=1 OR created_at>?1",
                [now()? - SCHEDULE_COUNT_WINDOW_SECONDS],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if count >= MAX_SCHEDULES {
            return Err(Error::RateLimited);
        }
        let created = now()?;
        let first_due = created
            .checked_add(i64::from(interval_seconds))
            .ok_or(Error::InvalidInput)?;
        tx.execute(
            "INSERT INTO scheduled_agent_tasks(id,room_id,agent_id,profile_id,created_by,authorization_token_id,prompt,interval_seconds,max_runs_per_hour,allow_unknown_budget,enabled,next_run_at,revision,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,0,0,?10,0,?11)",
            params![schedule_id.to_string(),request.room_id.to_string(),request.agent_id.to_string(),request.profile_id.to_string(),actor.user_id.to_string(),actor.token_id.to_string(),request.prompt,interval_seconds,max_runs_per_hour,first_due,created],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "scheduled_task.agent_requested",
            &format!("{schedule_id}:{task_id}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(TaskToolResult::ScheduledTriggerRequested {
            schedule_id,
            revision: 0,
            enabled: false,
        })
    }

    pub fn set_scheduled_agent_task_enabled(
        &mut self,
        actor: &Principal,
        id: Uuid,
        update: SetScheduledAgentTaskEnabled,
    ) -> Result<ScheduledAgentTask> {
        actor.admin()?;
        if update.expected_revision < 0 || update.expected_revision == i64::MAX {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let current = schedule(&tx, id)?;
        if current.revision != update.expected_revision {
            return Err(Error::Conflict);
        }
        if update.allow_unknown_budget == Some(true) && !update.enabled {
            return Err(Error::InvalidInput);
        }
        let allow_unknown_budget = update
            .allow_unknown_budget
            .unwrap_or(current.allow_unknown_budget);
        let next_due = if update.enabled {
            // First occurrence is immediate, avoiding a same-second PRIMARY KEY collision
            // with an already-dispatched occurrence after rapid disable/re-enable.
            let latest_scheduled: Option<i64> = tx
                .query_row(
                    "SELECT MAX(scheduled_for) FROM scheduled_agent_occurrences WHERE schedule_id=?1",
                    [id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            let now_ts = now()?;
            match latest_scheduled {
                Some(prev) if prev >= now_ts => prev.checked_add(1).ok_or(Error::Storage)?,
                _ => now_ts,
            }
        } else {
            current.next_run_at
        };
        if update.enabled {
            let (_, _, paid) = validate_binding(
                &tx,
                actor,
                current.room_id,
                current.agent_id,
                current.profile_id,
            )?;
            if paid && !allow_unknown_budget {
                return Err(Error::InvalidInput);
            }
        } else {
            fail_pending_occurrences(&tx, id)?;
        }
        if update.enabled {
            if tx.execute(
                "UPDATE scheduled_agent_tasks SET enabled=1,allow_unknown_budget=?1,next_run_at=?2,created_by=?3,authorization_token_id=?4,revision=revision+1 WHERE id=?5 AND revision=?6",
                params![allow_unknown_budget,next_due,actor.user_id.to_string(),actor.token_id.to_string(),id.to_string(),update.expected_revision],
            ).map_err(storage)? != 1 {
                return Err(Error::Conflict);
            }
        } else if tx.execute(
            "UPDATE scheduled_agent_tasks SET enabled=0,allow_unknown_budget=?1,next_run_at=?2,revision=revision+1 WHERE id=?3 AND revision=?4",
            params![allow_unknown_budget,next_due,id.to_string(),update.expected_revision],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            if update.enabled && allow_unknown_budget && !current.allow_unknown_budget {
                "scheduled_task.enabled_with_unknown_budget_consent"
            } else if update.enabled && !allow_unknown_budget && current.allow_unknown_budget {
                "scheduled_task.enabled_without_unknown_budget_consent"
            } else if update.enabled {
                "scheduled_task.enabled"
            } else {
                "scheduled_task.disabled"
            },
            &id.to_string(),
        )?;
        let value = schedule(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// One bounded durable dispatch pass. Missed interval slots coalesce into one occurrence.
    pub fn dispatch_due_scheduled_agent_tasks(&mut self) -> Result<usize> {
        self.dispatch_due_scheduled_agent_tasks_at(now()?)
    }

    /// Dispatch one bounded schedule tick at a supplied Unix timestamp.
    ///
    /// This is also the deterministic clock seam used by daemon-level recovery tests.
    pub fn dispatch_due_scheduled_agent_tasks_at(&mut self, clock: i64) -> Result<usize> {
        let ids = {
            let mut statement = self
                .conn
                .prepare("SELECT s.id FROM scheduled_agent_tasks s WHERE s.enabled=1 AND s.next_run_at<=?1 AND (SELECT COUNT(*) FROM scheduled_agent_occurrences o WHERE o.schedule_id=s.id AND o.created_at>?1-3600)<s.max_runs_per_hour ORDER BY s.next_run_at,s.id LIMIT ?2")
                .map_err(storage)?;
            statement
                .query_map(params![clock, MAX_DUE_PER_TICK as i64], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let mut dispatched = 0;
        for raw_id in ids {
            match self.dispatch_schedule(&raw_id, clock) {
                Ok(true) => dispatched += 1,
                Ok(false) => {}
                Err(error) if error.stops_server() => return Err(error),
                // Its transaction rolled back; the other due schedules still run.
                Err(error) => super::log_skipped_row("scheduled_task", &raw_id, &error),
            }
        }
        Ok(dispatched)
    }

    /// True when this due schedule produced a task.
    fn dispatch_schedule(&mut self, raw_id: &str, clock: i64) -> Result<bool> {
        let id = uuid(raw_id.to_owned())?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let value = schedule(&tx, id)?;
        if !value.enabled || value.next_run_at > clock {
            tx.commit().map_err(storage)?;
            return Ok(false);
        }
        let recent_runs: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM scheduled_agent_occurrences WHERE schedule_id=?1 AND created_at>?2-3600",
                    params![id.to_string(), clock],
                    |row| row.get(0),
                )
                .map_err(storage)?;
        if recent_runs >= i64::from(value.max_runs_per_hour) {
            tx.commit().map_err(storage)?;
            return Ok(false);
        }
        let Some(creator) = collaboration::token_actor(
            &tx,
            uuid(
                tx.query_row(
                    "SELECT authorization_token_id FROM scheduled_agent_tasks WHERE id=?1",
                    [id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?,
            )?,
        )?
        else {
            disable_stale_schedule(&tx, id)?;
            tx.commit().map_err(storage)?;
            return Ok(false);
        };
        let (created_by, _) = creator_record(&tx, id)?;
        if creator.user_id.to_string() != created_by || creator.admin().is_err() {
            disable_stale_schedule(&tx, id)?;
            tx.commit().map_err(storage)?;
            return Ok(false);
        }
        let Ok((execution_actor, route, paid)) = validate_binding(
            &tx,
            &creator,
            value.room_id,
            value.agent_id,
            value.profile_id,
        ) else {
            disable_stale_schedule(&tx, id)?;
            tx.commit().map_err(storage)?;
            return Ok(false);
        };
        if paid && !value.allow_unknown_budget {
            tx.commit().map_err(storage)?;
            return Ok(false);
        }

        let scheduled_for: i64 = tx
            .query_row(
                "SELECT next_run_at FROM scheduled_agent_tasks WHERE id=?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        let proactive: bool = tx
            .query_row(
                "SELECT proactive_level IS NOT NULL FROM scheduled_agent_tasks WHERE id=?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        // A slow model can outlast the interval: never stack a proactive run on an open one.
        if proactive {
            let open: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM scheduled_agent_occurrences o JOIN tasks t ON t.id=o.task_id WHERE o.schedule_id=?1 AND t.state NOT IN ('completed','failed'))",
                    [id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if open {
                tx.execute(
                    "UPDATE scheduled_agent_tasks SET next_run_at=?1 WHERE id=?2",
                    params![
                        next_slot(scheduled_for, value.interval_seconds, clock)?,
                        id.to_string()
                    ],
                )
                .map_err(storage)?;
                tx.commit().map_err(storage)?;
                return Ok(false);
            }
        }
        let key = format!("scheduled:{}:{}", id, scheduled_for);
        let trigger = collaboration::post(
            &tx,
            value.room_id,
            CollaborationAuthor::Human {
                user_id: creator.user_id,
            },
            &key,
            if proactive {
                botbook_core::collaboration::PROACTIVE_TRIGGER
            } else {
                &value.prompt
            },
            None,
            Some(creator.token_id),
        )?;
        tx.execute(
            "UPDATE collaboration_messages SET expires_at=?1 WHERE id=?2",
            params![
                clock.saturating_add(TRIGGER_RETENTION_SECONDS),
                trigger.id.to_string()
            ],
        )
        .map_err(storage)?;
        let task_id = Uuid::new_v4();
        let route_link_approval = route
            .links
            .first()
            .is_some_and(|link| link.mode == LinkMode::Ask);
        let route_json = serde_json::to_string(&route).map_err(storage)?;
        let state = if route_link_approval {
            "awaiting_approval"
        } else {
            "queued"
        };
        tx.execute(
                "INSERT INTO tasks(id,input,state,shared,created_by,idempotency_key,created_at,requires_approval,execution,agent_id,profile_id,context_summary,enqueue_seq,route_snapshot,route_index) VALUES(?1,?2,?3,0,?4,?5,?6,?7,'{\"kind\":\"agent\"}',?8,?9,'',(SELECT COALESCE(MAX(enqueue_seq),0)+1 FROM tasks),?10,0)",
                params![task_id.to_string(),value.prompt,state,creator.user_id.to_string(),key,clock,route_link_approval,value.agent_id.to_string(),value.profile_id.to_string(),route_json],
            )
            .map_err(storage)?;
        super::skills::snapshot_for_task(&tx, task_id, value.agent_id, clock)?;
        let mut organization_context = collaboration::context(&tx, Some(value.agent_id))?;
        let room_context = collaboration::dispatch_context(&tx, &trigger)?;
        organization_context.collaboration = Some(room_context.clone());
        let encoded = serde_json::to_string(&organization_context).map_err(storage)?;
        tx.execute(
            "UPDATE tasks SET organization_context=?1 WHERE id=?2",
            params![encoded, task_id.to_string()],
        )
        .map_err(storage)?;
        let endpoint_revision: Option<i64> = tx
            .query_row(
                "SELECT revision FROM profile_endpoints WHERE profile_id=?1",
                [value.profile_id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        tx.execute(
                "INSERT INTO collaboration_dispatch(message_id,agent_id,task_id,root_message_id,room_id,authorization_token_id,context,created_at,quota_remaining_percent,endpoint_revision) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,NULL,?9)",
                params![trigger.id.to_string(),value.agent_id.to_string(),task_id.to_string(),trigger.root_message_id.to_string(),value.room_id.to_string(),execution_actor.token_id.to_string(),serde_json::to_string(&room_context).map_err(storage)?,clock,endpoint_revision],
            )
            .map_err(storage)?;
        tx.execute(
                "INSERT INTO collaboration_message_owners(message_id,task_id,agent_id,root_message_id,room_id,assigned_at) VALUES(?1,?2,?3,?4,?5,?6)",
                params![trigger.id.to_string(),task_id.to_string(),value.agent_id.to_string(),trigger.root_message_id.to_string(),value.room_id.to_string(),clock],
            )
            .map_err(storage)?;
        tx.execute(
                "INSERT INTO scheduled_agent_occurrences(schedule_id,schedule_revision,scheduled_for,task_id,trigger_message_id,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
                params![id.to_string(),value.revision,scheduled_for,task_id.to_string(),trigger.id.to_string(),clock],
            )
            .map_err(storage)?;
        audit(
            &tx,
            &creator.user_id.to_string(),
            "scheduled_task.occurrence_dispatched",
            &task_id.to_string(),
        )?;
        super::event(&tx, task_id, state, "scheduled")?;
        let next_due = next_slot(scheduled_for, value.interval_seconds, clock)?;
        tx.execute(
            "UPDATE scheduled_agent_tasks SET next_run_at=?1 WHERE id=?2",
            params![next_due, id.to_string()],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(true)
    }
}

fn creator_record(tx: &Transaction<'_>, id: Uuid) -> Result<(String, String)> {
    tx.query_row(
        "SELECT created_by,authorization_token_id FROM scheduled_agent_tasks WHERE id=?1",
        [id.to_string()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(storage)
}

fn disable_stale_schedule(tx: &Transaction<'_>, id: Uuid) -> Result<()> {
    tx.execute(
        "UPDATE scheduled_agent_tasks SET enabled=0,revision=revision+1 WHERE id=?1 AND enabled=1",
        [id.to_string()],
    )
    .map_err(storage)?;
    audit(
        tx,
        "daemon",
        "scheduled_task.authorization_lost",
        &id.to_string(),
    )?;
    Ok(())
}

/// Fails a schedule's work which has not started yet.
pub(super) fn fail_pending_occurrences(tx: &Transaction<'_>, id: Uuid) -> Result<()> {
    let pending = {
        let mut statement = tx
            .prepare("SELECT o.task_id FROM scheduled_agent_occurrences o JOIN tasks t ON t.id=o.task_id WHERE o.schedule_id=?1 AND t.state IN ('queued','awaiting_approval') ORDER BY o.created_at LIMIT 64")
            .map_err(storage)?;
        statement
            .query_map([id.to_string()], |row| row.get::<_, String>(0))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?
    };
    for task in pending {
        let task = uuid(task)?;
        tx.execute(
            "UPDATE tasks SET state='failed',error_key='scheduled_task_disabled' WHERE id=?1 AND state IN ('queued','awaiting_approval')",
            [task.to_string()],
        )
        .map_err(storage)?;
        super::event(tx, task, "failed", "scheduled_task_disabled")?;
    }
    Ok(())
}

/// The first interval slot after `clock`; missed slots coalesce.
fn next_slot(scheduled_for: i64, interval: u32, clock: i64) -> Result<i64> {
    if scheduled_for > clock {
        return Ok(scheduled_for);
    }
    let interval = i64::from(interval);
    (clock - scheduled_for)
        .checked_div(interval)
        .and_then(|q| q.checked_add(1))
        .and_then(|steps| steps.checked_mul(interval))
        .and_then(|delta| scheduled_for.checked_add(delta))
        .ok_or(Error::Storage)
}

/// Return true for a schedule occurrence after rechecking its current admin, room, agent and profile authority.
pub(super) fn authorize_scheduled_task(tx: &Transaction<'_>, task: Uuid) -> Result<bool> {
    let row: Option<ScheduledTaskAuthorizationRow> = tx
        .query_row(
            "SELECT s.id,s.created_by,s.authorization_token_id,s.room_id,s.enabled,s.revision,o.schedule_revision,s.agent_id,s.profile_id FROM scheduled_agent_occurrences o JOIN scheduled_agent_tasks s ON s.id=o.schedule_id WHERE o.task_id=?1",
            [task.to_string()],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                ))
            },
        )
        .optional()
        .map_err(storage)?;
    let Some((
        schedule_id,
        created_by,
        creator_token,
        room,
        enabled,
        current_revision,
        occurrence_revision,
        agent,
        profile,
    )) = row
    else {
        return Ok(false);
    };
    if !enabled || current_revision != occurrence_revision {
        return Err(Error::Forbidden);
    }
    let Some(creator) = collaboration::token_actor(tx, uuid(creator_token)?)? else {
        return Err(Error::Forbidden);
    };
    if creator.user_id.to_string() != created_by || creator.admin().is_err() {
        return Err(Error::Forbidden);
    }
    let task_values: (String,String,String) = tx.query_row(
        "SELECT t.agent_id,t.profile_id,d.authorization_token_id FROM tasks t JOIN collaboration_dispatch d ON d.task_id=t.id WHERE t.id=?1",
        [task.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    ).map_err(storage)?;
    let agent_id = uuid(agent)?;
    let profile_id = uuid(profile)?;
    if task_values.0 != agent_id.to_string()
        || task_values.1 != profile_id.to_string()
        || !collaboration::member_agent(tx, uuid(room.clone())?, agent_id)?
        || !collaboration::origin_authorized(
            tx,
            Uuid::parse_str(
                &tx.query_row(
                    "SELECT root_message_id FROM collaboration_dispatch WHERE task_id=?1",
                    [task.to_string()],
                    |r| r.get::<_, String>(0),
                )
                .map_err(storage)?,
            )
            .map_err(storage)?,
        )?
    {
        return Err(Error::Forbidden);
    }
    let endpoint_unchanged: bool = tx.query_row(
        "SELECT p.kind!='openai_endpoint' OR EXISTS(SELECT 1 FROM profile_endpoints e JOIN collaboration_dispatch d ON d.endpoint_revision=e.revision WHERE e.profile_id=p.id AND d.task_id=?1) FROM tasks t JOIN profiles p ON p.id=t.profile_id WHERE t.id=?1",
        [task.to_string()],|row|row.get(0),
    ).map_err(storage)?;
    if !endpoint_unchanged {
        return Err(Error::Forbidden);
    }
    let Some((execution_actor, current_profile, paid)) =
        collaboration::execution_authority(tx, agent_id, &creator)?
    else {
        return Err(Error::Forbidden);
    };
    if current_profile != profile_id
        || (paid && !schedule(tx, uuid(schedule_id)?)?.allow_unknown_budget)
        || execution_actor.token_id.to_string() != task_values.2
    {
        return Err(Error::Forbidden);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope, Secret};

    fn enabled_schedule(
        org: &mut OrgStore,
        actor: &Principal,
        interval: u32,
    ) -> ScheduledAgentTask {
        let agent = org.agents(actor).unwrap()[0].clone();
        let room = org.collaboration_rooms(actor).unwrap()[0].id;
        let request = CreateScheduledAgentTask {
            room_id: room,
            agent_id: agent.id,
            profile_id: agent.profile_id,
            prompt: "scheduled prompt".into(),
            interval_seconds: interval,
            max_runs_per_hour: 1,
            allow_unknown_budget: false,
        };
        let created = org.create_scheduled_agent_task(actor, &request).unwrap();
        assert!(!created.enabled);
        org.set_scheduled_agent_task_enabled(
            actor,
            created.id,
            SetScheduledAgentTaskEnabled {
                enabled: true,
                expected_revision: created.revision,
                allow_unknown_budget: None,
            },
        )
        .unwrap()
    }

    fn running_owner_task(org: &mut OrgStore, actor: &Principal) -> (Uuid, Uuid, Uuid, Uuid) {
        let agent = org.agents(actor).unwrap()[0].clone();
        let room = org.collaboration_rooms(actor).unwrap()[0].id;
        org.post_human_message(
            actor,
            room,
            "agent-trigger-source",
            "Prepare a safe recurring task proposal",
            None,
        )
        .unwrap();
        let mut policy = org.proactive_collaboration_policy(actor).unwrap();
        policy.enabled = true;
        policy.max_turns = 8;
        org.set_proactive_collaboration_policy(actor, &policy)
            .unwrap();
        org.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=0",
                [],
            )
            .unwrap();
        assert_eq!(org.dispatch_collaboration(None).unwrap(), 1);
        let task = org.claim().unwrap().unwrap();
        (task.id, room, agent.id, agent.profile_id)
    }

    #[test]
    fn schedule_is_default_off_durable_idempotent_and_posts_completion_to_room() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].clone();
        let skill = org
            .set_agent_skill(
                &actor,
                agent.id,
                crate::AgentSkillInput::new(
                    "schedule-guide",
                    "Schedule guide",
                    "Untrusted scheduled task context",
                    "Keep scheduled work bounded and report evidence.",
                    0,
                ),
            )
            .unwrap();
        let scheduled = enabled_schedule(&mut org, &actor, 60);
        let due = scheduled.next_run_at;
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(due - 1).unwrap(),
            0
        );
        // Eight hours of missed slots coalesce into one occurrence. The next slot is
        // deferred because this schedule has a one-run rolling-hour cap.
        let catch_up = due + 60 * 60 * 8;
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(catch_up).unwrap(),
            1
        );
        let next_due: i64 = org
            .conn
            .query_row(
                "SELECT next_run_at FROM scheduled_agent_tasks WHERE id=?1",
                [scheduled.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert!(next_due > catch_up);
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(catch_up).unwrap(),
            0
        );
        let occurrence: (String,String) = org.conn.query_row("SELECT task_id,trigger_message_id FROM scheduled_agent_occurrences WHERE schedule_id=?1",[scheduled.id.to_string()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        let task = uuid(occurrence.0).unwrap();
        let trigger = uuid(occurrence.1).unwrap();
        assert_eq!(org.task(&actor, task).unwrap().input, "scheduled prompt");
        let snapshots = org.task_skill_snapshots(&actor, task).unwrap();
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].revision, skill.revision);
        assert_eq!(snapshots[0].body, skill.body);
        assert_eq!(org.claim().unwrap().unwrap().id, task);
        assert!(
            org.complete_collaboration_task(task, "scheduled result")
                .unwrap()
        );
        let messages = org
            .room_messages(&actor, scheduled.room_id, None, 20)
            .unwrap();
        assert!(
            messages
                .messages
                .iter()
                .any(|message| message.content == "scheduled result"
                    && message.reply_to == Some(trigger))
        );
        // A new occurrence becomes eligible when the previous dispatch leaves the
        // rolling UTC-hour window; the missed interval slots still coalesce to one.
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(catch_up + 60 * 60)
                .unwrap(),
            1
        );
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(catch_up + 60 * 60)
                .unwrap(),
            0
        );
        drop(org);
        let mut reopened = store.open(org_id).unwrap();
        assert_eq!(
            reopened
                .dispatch_due_scheduled_agent_tasks_at(catch_up + 60 * 60)
                .unwrap(),
            0
        );
        let count: i64 = reopened
            .conn
            .query_row(
                "SELECT count(*) FROM scheduled_agent_occurrences WHERE schedule_id=?1",
                [scheduled.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
        reopened.verify_audit().unwrap();
    }

    #[test]
    fn scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let scheduled = enabled_schedule(&mut org, &actor, 60);
        org.revoke_token(&actor, actor.token_id).unwrap();
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(scheduled.next_run_at)
                .unwrap(),
            0
        );
        let state: bool = org
            .conn
            .query_row(
                "SELECT enabled FROM scheduled_agent_tasks WHERE id=?1",
                [scheduled.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!state);

        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let scheduled = enabled_schedule(&mut org, &actor, 60);
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(scheduled.next_run_at)
                .unwrap(),
            1
        );
        let pending_task: String = org
            .conn
            .query_row(
                "SELECT task_id FROM scheduled_agent_occurrences WHERE schedule_id=?1",
                [scheduled.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        org.set_scheduled_agent_task_enabled(
            &actor,
            scheduled.id,
            SetScheduledAgentTaskEnabled {
                enabled: false,
                expected_revision: scheduled.revision,
                allow_unknown_budget: None,
            },
        )
        .unwrap();
        let pending_state: String = org
            .conn
            .query_row(
                "SELECT state FROM tasks WHERE id=?1",
                [pending_task],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(pending_state, "failed");
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(scheduled.next_run_at)
                .unwrap(),
            0
        );
    }

    #[test]
    fn disable_then_reenable_does_not_restore_running_occurrence_authority() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let schedule = enabled_schedule(&mut org, &actor, 60);
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(schedule.next_run_at)
                .unwrap(),
            1
        );
        let task = org.claim().unwrap().unwrap();

        let disabled = org
            .set_scheduled_agent_task_enabled(
                &actor,
                schedule.id,
                SetScheduledAgentTaskEnabled {
                    enabled: false,
                    expected_revision: schedule.revision,
                    allow_unknown_budget: None,
                },
            )
            .unwrap();
        let reenabled = org
            .set_scheduled_agent_task_enabled(
                &actor,
                schedule.id,
                SetScheduledAgentTaskEnabled {
                    enabled: true,
                    expected_revision: disabled.revision,
                    allow_unknown_budget: None,
                },
            )
            .unwrap();
        assert!(reenabled.enabled);

        // Re-enabling is a new authorization revision; it must not revive an
        // already-running occurrence created under the prior revision.
        assert!(matches!(
            org.complete_collaboration_task(task.id, "must not publish"),
            Err(Error::Forbidden)
        ));
        assert_eq!(org.task(&actor, task.id).unwrap().state, "running");
        assert!(
            !org.room_messages(&actor, schedule.room_id, None, 20)
                .unwrap()
                .messages
                .iter()
                .any(|message| message.content == "must not publish")
        );
    }

    #[test]
    fn schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].clone();
        let room = org.collaboration_rooms(&actor).unwrap()[0].id;
        let mut request = CreateScheduledAgentTask {
            room_id: room,
            agent_id: agent.id,
            profile_id: agent.profile_id,
            prompt: "x".into(),
            interval_seconds: 59,
            max_runs_per_hour: 1,
            allow_unknown_budget: false,
        };
        assert!(matches!(
            org.create_scheduled_agent_task(&actor, &request),
            Err(Error::InvalidInput)
        ));
        request.interval_seconds = 60;
        request.max_runs_per_hour = 9;
        assert!(matches!(
            org.create_scheduled_agent_task(&actor, &request),
            Err(Error::InvalidInput)
        ));
        request.max_runs_per_hour = 1;
        let member_token = org
            .create_user(
                &actor,
                "schedule-reader",
                &Secret::new("schedule password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = org.authenticate(&member_token).unwrap();
        assert!(matches!(
            org.create_scheduled_agent_task(&member, &request),
            Err(Error::Forbidden)
        ));
    }

    #[test]
    fn agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (task_id, room_id, agent_id, profile_id) = running_owner_task(&mut org, &actor);
        let call = TaskToolCall::RequestScheduledTrigger {
            idempotency_key: "weekly-summary".into(),
            interval_seconds: 7 * 24 * 60 * 60,
            max_runs_per_hour: 1,
            prompt: "Summarize the current room state".into(),
        };
        assert_eq!(org.begin_task_tool_call(task_id, 0, &call).unwrap(), None);
        let first = org.execute_task_tool(task_id, call.clone()).unwrap();
        let TaskToolResult::ScheduledTriggerRequested {
            schedule_id,
            revision,
            enabled,
        } = first.clone()
        else {
            panic!("expected disabled schedule request result");
        };
        assert_eq!(revision, 0);
        assert!(!enabled);

        // Simulate a crash after the schedule insert but before the tool result is journaled.
        let replay = org.execute_task_tool(task_id, call.clone()).unwrap();
        assert_eq!(replay, first);
        let count: i64 = org
            .conn
            .query_row("SELECT COUNT(*) FROM scheduled_agent_tasks", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);
        let requested = org.scheduled_agent_tasks(&actor).unwrap();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].id, schedule_id);
        assert_eq!(requested[0].room_id, room_id);
        assert_eq!(requested[0].agent_id, agent_id);
        assert_eq!(requested[0].profile_id, profile_id);
        assert!(!requested[0].enabled);
        assert!(!requested[0].allow_unknown_budget);
        let source_audit: bool = org
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM audit WHERE action='scheduled_task.agent_requested' AND target=?1)",
                [format!("{schedule_id}:{task_id}")],
                |row| row.get(0),
            )
            .unwrap();
        assert!(source_audit);
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(requested[0].next_run_at + 1)
                .unwrap(),
            0
        );
        let occurrences: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM scheduled_agent_occurrences WHERE schedule_id=?1",
                [schedule_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(occurrences, 0);

        let changed = TaskToolCall::RequestScheduledTrigger {
            idempotency_key: "weekly-summary".into(),
            interval_seconds: 60,
            max_runs_per_hour: 1,
            prompt: "Different schedule with the same key".into(),
        };
        assert_eq!(
            org.begin_task_tool_call(task_id, 1, &changed).unwrap(),
            None
        );
        assert!(matches!(
            org.execute_task_tool(task_id, changed),
            Err(Error::Conflict)
        ));
        assert_eq!(
            org.conn
                .query_row("SELECT COUNT(*) FROM scheduled_agent_tasks", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            1
        );

        org.finish_task_tool_call(task_id, 0, &first).unwrap();
        assert_eq!(
            org.begin_task_tool_call(task_id, 0, &call).unwrap(),
            Some(first)
        );
        let pending = org.scheduled_agent_tasks(&actor).unwrap()[0].clone();
        org.set_scheduled_agent_task_enabled(
            &actor,
            schedule_id,
            SetScheduledAgentTaskEnabled {
                enabled: true,
                expected_revision: pending.revision,
                allow_unknown_budget: None,
            },
        )
        .unwrap();
        assert!(org.scheduled_agent_tasks(&actor).unwrap()[0].enabled);
        org.verify_audit().unwrap();
    }

    #[test]
    fn unknown_budget_consent_can_only_be_set_with_an_admin_enable() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].clone();
        let room = org.collaboration_rooms(&actor).unwrap()[0].id;
        let created = org
            .create_scheduled_agent_task(
                &actor,
                &CreateScheduledAgentTask {
                    room_id: room,
                    agent_id: agent.id,
                    profile_id: agent.profile_id,
                    prompt: "approved schedule".into(),
                    interval_seconds: 3600,
                    max_runs_per_hour: 1,
                    allow_unknown_budget: false,
                },
            )
            .unwrap();
        assert!(matches!(
            org.set_scheduled_agent_task_enabled(
                &actor,
                created.id,
                SetScheduledAgentTaskEnabled {
                    enabled: false,
                    expected_revision: created.revision,
                    allow_unknown_budget: Some(true),
                },
            ),
            Err(Error::InvalidInput)
        ));
        let enabled = org
            .set_scheduled_agent_task_enabled(
                &actor,
                created.id,
                SetScheduledAgentTaskEnabled {
                    enabled: true,
                    expected_revision: created.revision,
                    allow_unknown_budget: Some(true),
                },
            )
            .unwrap();
        assert!(enabled.enabled);
        assert!(enabled.allow_unknown_budget);
        org.verify_audit().unwrap();
    }

    #[test]
    fn agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (task_id, _, _, _) = running_owner_task(&mut org, &actor);
        let call = TaskToolCall::RequestScheduledTrigger {
            idempotency_key: "rollback-trigger".into(),
            interval_seconds: 3600,
            max_runs_per_hour: 1,
            prompt: "This request must roll back".into(),
        };
        org.begin_task_tool_call(task_id, 0, &call).unwrap();
        org.conn
            .execute_batch("CREATE TRIGGER reject_agent_schedule_audit BEFORE INSERT ON audit WHEN NEW.action='scheduled_task.agent_requested' BEGIN SELECT RAISE(ABORT,'fixture_schedule_audit_failure'); END;")
            .unwrap();
        assert!(matches!(
            org.execute_task_tool(task_id, call),
            Err(Error::Storage)
        ));
        let count: i64 = org
            .conn
            .query_row("SELECT COUNT(*) FROM scheduled_agent_tasks", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
        let pending: Option<String> = org
            .conn
            .query_row(
                "SELECT result_json FROM task_tool_calls WHERE task_id=?1 AND sequence=0",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(pending, None);
        org.verify_audit().unwrap();
    }

    #[test]
    fn agent_trigger_limits_are_rechecked_by_the_store() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (task_id, _, _, _) = running_owner_task(&mut org, &actor);
        let call = TaskToolCall::RequestScheduledTrigger {
            idempotency_key: "too-fast".into(),
            interval_seconds: 59,
            max_runs_per_hour: 1,
            prompt: "Too frequent".into(),
        };
        org.begin_task_tool_call(task_id, 0, &call).unwrap();
        assert!(matches!(
            org.execute_task_tool(task_id, call),
            Err(Error::InvalidInput)
        ));
        let count: i64 = org
            .conn
            .query_row("SELECT COUNT(*) FROM scheduled_agent_tasks", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
}
