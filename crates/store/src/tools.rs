//! Fixed, task-scoped host tools. The model supplies only typed arguments;
//! organization, actor, and task authority are derived from persisted state.
use crate::{OrgStore, bus, collaboration, storage, validate_actor};
use botbook_core::{Error, Principal, Result, TaskToolAccess, TaskToolCall, TaskToolResult, Uuid};
use rusqlite::{OptionalExtension, params};

/// Tool payloads and returned artifact content are capped independently from
/// the larger administrative artifact API.
pub const MAX_TASK_TOOL_ARTIFACT_BYTES: usize = 1024 * 1024;

impl OrgStore {
    /// Returns only a schema-selection hint derived from live task provenance.
    /// Store operations re-derive and enforce their own authority.
    pub fn task_tool_access(&self, task_id: Uuid) -> Result<TaskToolAccess> {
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
        if !tool_allowed(access, &call) {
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
        }
    }

    fn task_tool_actor(&self, task_id: Uuid) -> Result<(Principal, TaskToolAccess)> {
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
            tx.commit().map_err(storage)?;
            return Ok((actor, TaskToolAccess::CollaborationOwner));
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

fn tool_allowed(access: TaskToolAccess, call: &TaskToolCall) -> bool {
    match access {
        TaskToolAccess::None => false,
        TaskToolAccess::CollaborationOwner => matches!(
            call,
            TaskToolCall::PublishArtifact { .. }
                | TaskToolCall::SendRequest { .. }
                | TaskToolCall::GrantArtifact { .. }
                | TaskToolCall::SubmitResult { .. }
        ),
        TaskToolAccess::BusRecipient => matches!(
            call,
            TaskToolCall::ReadArtifact { .. } | TaskToolCall::SubmitResult { .. }
        ),
    }
}
