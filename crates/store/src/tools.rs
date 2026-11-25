//! Fixed, task-scoped host tools. The model supplies only typed arguments;
//! organization, actor, and task authority are derived from persisted state.
use crate::{OrgStore, collaboration, storage, validate_actor};
use botbook_core::{Error, Principal, Result, TaskToolCall, TaskToolResult, Uuid};
use rusqlite::{OptionalExtension, params};

/// Tool payloads and returned artifact content are capped independently from
/// the larger administrative artifact API.
pub const MAX_TASK_TOOL_ARTIFACT_BYTES: usize = 1024 * 1024;

impl OrgStore {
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
        let (actor, is_collaboration_task) = self.task_tool_actor(task_id)?;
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
                if !is_collaboration_task {
                    return Err(Error::Forbidden);
                }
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

    fn task_tool_actor(&self, task_id: Uuid) -> Result<(Principal, bool)> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        let provenance: Option<(String, bool, String)> = tx
            .query_row(
                "SELECT d.authorization_token_id,1,d.task_id FROM collaboration_dispatch d JOIN tasks t ON t.id=d.task_id JOIN collaboration_message_owners o ON o.task_id=d.task_id WHERE d.task_id=?1 AND t.state='running' UNION ALL SELECT d.authorization_token_id,0,b.sender_task_id FROM agent_bus_requests b JOIN tasks t ON t.id=b.task_id JOIN collaboration_dispatch d ON d.task_id=b.sender_task_id WHERE b.task_id=?1 AND t.state='running' AND b.state='delivering' AND t.agent_id=b.recipient_agent_id LIMIT 1",
                [task_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((token, is_collaboration_task, source_task)) = provenance else {
            return Err(Error::Forbidden);
        };
        let actor = collaboration::token_actor(&tx, Uuid::parse_str(&token).map_err(storage)?)?
            .ok_or(Error::Forbidden)?;
        actor.write()?;
        validate_actor(&tx, &actor)?;
        collaboration::authorize_collaboration_task(
            &tx,
            Uuid::parse_str(&source_task).map_err(storage)?,
        )?;
        let creator_matches: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND state='running' AND created_by=?2)",
            params![task_id.to_string(), actor.user_id.to_string()],
            |row| row.get(0),
        ).map_err(storage)?;
        if !creator_matches {
            return Err(Error::Forbidden);
        }
        tx.commit().map_err(storage)?;
        Ok((actor, is_collaboration_task))
    }
}
