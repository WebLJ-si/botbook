//! One-time, administrator-granted artifact handoff between pinned nodes.
//!
//! This is a storage contract only. It does not start listeners or choose peers.
use super::{OrgStore, audit, now, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

/// Max artifact bytes after the 141-byte inner handoff header in the 1 MiB node frame.
pub const MAX_REMOTE_ARTIFACT_BYTES: usize = 1_048_435;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteArtifactGrant {
    pub transfer_id: Uuid,
    pub sha256: String,
    pub size_bytes: u64,
    pub source_pin_revision: i64,
    pub destination_pin_revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteArtifactReceipt {
    pub transfer_id: Uuid,
    pub sha256: String,
    pub size_bytes: u64,
    pub destination_task_id: Uuid,
}

fn approved_pin_revision(tx: &Transaction<'_>, node_id: Uuid) -> Result<i64> {
    let row: Option<(String, i64)> = tx
        .query_row(
            "SELECT state,revision FROM approved_node_certificates WHERE node_id=?1",
            [node_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    match row {
        Some((state, revision)) if state == "approved" && revision > 0 => Ok(revision),
        Some(_) => Err(Error::Forbidden),
        None => Err(Error::NotFound),
    }
}

#[derive(Debug, Clone)]
struct DestinationTask {
    agent_id: String,
    created_by: String,
    token_id: String,
    state: String,
}

#[derive(Debug, Clone, Copy)]
struct RemoteTransferBinding {
    transfer_id: Uuid,
    source_node_id: Uuid,
    destination_node_id: Uuid,
    source_task_id: Uuid,
    destination_task_id: Uuid,
}

type GrantSnapshotRow = (
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
    String,
);
type GrantSnapshot = (String, String, i64, i64, String);

fn destination_task(tx: &Transaction<'_>, task_id: Uuid) -> Result<DestinationTask> {
    let row: Option<(String, String, String, String)> = tx
        .query_row(
            "SELECT d.agent_id,t.created_by,d.authorization_token_id,t.state FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id JOIN tasks t ON t.id=d.task_id WHERE d.task_id=?1",
            [task_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(storage)?;
    let (agent_id, created_by, token_id, state) = row.ok_or(Error::Forbidden)?;
    if !matches!(state.as_str(), "awaiting_approval" | "queued" | "running") {
        return Err(Error::Forbidden);
    }
    Ok(DestinationTask {
        agent_id,
        created_by,
        token_id,
        state,
    })
}

fn digest_is_canonical(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl OrgStore {
    /// Creates an immutable explicit destination authorization. Only an org
    /// administrator can create it; transport authentication alone grants no access.
    #[allow(clippy::too_many_arguments)]
    pub fn grant_remote_artifact_to_task(
        &mut self,
        actor: &Principal,
        transfer_id: Uuid,
        source_node_id: Uuid,
        source_task_id: Uuid,
        destination_node_id: Uuid,
        destination_task_id: Uuid,
        sha256: &str,
        size_bytes: u64,
    ) -> Result<RemoteArtifactGrant> {
        actor.admin()?;
        if transfer_id.is_nil()
            || source_node_id.is_nil()
            || destination_node_id.is_nil()
            || source_task_id.is_nil()
            || destination_task_id.is_nil()
            || source_node_id == destination_node_id
            || !digest_is_canonical(sha256)
            || size_bytes > MAX_REMOTE_ARTIFACT_BYTES as u64
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let source_revision = approved_pin_revision(&tx, source_node_id)?;
        let destination_revision = approved_pin_revision(&tx, destination_node_id)?;
        let task = destination_task(&tx, destination_task_id)?;
        let transfer_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM remote_artifact_grants WHERE transfer_id=?1)",
                [transfer_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if transfer_exists {
            return Err(Error::Conflict);
        }
        let at = now()?;
        tx.execute(
            "INSERT INTO remote_artifact_grants(transfer_id,source_node_id,source_task_id,destination_node_id,destination_task_id,destination_agent_id,destination_created_by,destination_token_id,sha256,size_bytes,source_pin_revision,destination_pin_revision,granted_by,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![transfer_id.to_string(), source_node_id.to_string(), source_task_id.to_string(), destination_node_id.to_string(), destination_task_id.to_string(), task.agent_id, task.created_by, task.token_id, sha256, i64::try_from(size_bytes).map_err(storage)?, source_revision, destination_revision, actor.user_id.to_string(), at],
        ).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "artifact.remote_granted",
            &format!("{transfer_id}:{sha256}:{destination_task_id}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(RemoteArtifactGrant {
            transfer_id,
            sha256: sha256.to_owned(),
            size_bytes,
            source_pin_revision: source_revision,
            destination_pin_revision: destination_revision,
        })
    }

    /// Revalidates the one-time grant, task provenance and both current node
    /// pins, then stores the bounded content-addressed bytes and consumes it.
    #[allow(clippy::too_many_arguments)]
    pub fn receive_remote_artifact_for_task(
        &mut self,
        destination_task_id: Uuid,
        transfer_id: Uuid,
        source_node_id: Uuid,
        destination_node_id: Uuid,
        source_task_id: Uuid,
        sha256: &str,
        bytes: &[u8],
    ) -> Result<RemoteArtifactReceipt> {
        if transfer_id.is_nil()
            || source_node_id.is_nil()
            || destination_node_id.is_nil()
            || source_node_id == destination_node_id
            || !digest_is_canonical(sha256)
            || bytes.len() > MAX_REMOTE_ARTIFACT_BYTES
        {
            return Err(Error::InvalidInput);
        }
        if super::artifacts::digest(bytes) != sha256 {
            return Err(Error::InvalidInput);
        }
        let (actor, _) = self.task_tool_actor(destination_task_id)?;
        actor.write()?;
        let binding = RemoteTransferBinding {
            transfer_id,
            source_node_id,
            destination_node_id,
            source_task_id,
            destination_task_id,
        };
        let snapshot = self.remote_grant_snapshot(binding, sha256, bytes.len() as u64)?;
        if snapshot.0 != actor.user_id.to_string() || snapshot.1 != actor.token_id.to_string() {
            return Err(Error::Forbidden);
        }
        if approved_pin_revision_for_store(self, source_node_id)? != snapshot.2
            || approved_pin_revision_for_store(self, destination_node_id)? != snapshot.3
        {
            return Err(Error::Forbidden);
        }
        let already_received_precheck: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM remote_artifact_receipts WHERE transfer_id=?1)",
                [transfer_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if already_received_precheck {
            return Err(Error::Conflict);
        }
        // put_artifact writes atomically and verifies SHA-256 before a receipt
        // can make the blob visible through task-scoped reads. A concurrent
        // duplicate may leave the same immutable blob, but only one receipt wins.
        let artifact = self.put_artifact(&actor, bytes)?;
        if artifact.sha256 != sha256 || artifact.size_bytes != bytes.len() as u64 {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, &actor)?;
        super::collaboration::authorize_collaboration_task(&tx, destination_task_id)?;
        let task = destination_task(&tx, destination_task_id)?;
        if task.state != "running"
            || task.created_by != snapshot.0
            || task.token_id != snapshot.1
            || task.agent_id != snapshot.4
            || approved_pin_revision(&tx, source_node_id)? != snapshot.2
            || approved_pin_revision(&tx, destination_node_id)? != snapshot.3
        {
            return Err(Error::Forbidden);
        }
        let already_received: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM remote_artifact_receipts WHERE transfer_id=?1)",
                [transfer_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if already_received {
            return Err(Error::Conflict);
        }
        tx.execute(
            "INSERT INTO remote_artifact_receipts(transfer_id,sha256,size_bytes,received_by,received_at) VALUES(?1,?2,?3,?4,?5)",
            params![transfer_id.to_string(), sha256, i64::try_from(bytes.len()).map_err(storage)?, actor.user_id.to_string(), now()?],
        ).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "artifact.remote_received",
            &format!("{transfer_id}:{sha256}:{destination_task_id}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(RemoteArtifactReceipt {
            transfer_id,
            sha256: sha256.to_owned(),
            size_bytes: bytes.len() as u64,
            destination_task_id,
        })
    }

    fn remote_grant_snapshot(
        &self,
        binding: RemoteTransferBinding,
        sha256: &str,
        size_bytes: u64,
    ) -> Result<GrantSnapshot> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        let row: Option<GrantSnapshotRow> = tx
            .query_row(
                "SELECT destination_created_by,destination_token_id,source_node_id,destination_node_id,source_task_id,source_pin_revision,destination_pin_revision,size_bytes,destination_agent_id FROM remote_artifact_grants WHERE transfer_id=?1 AND destination_task_id=?2 AND sha256=?3",
                params![binding.transfer_id.to_string(), binding.destination_task_id.to_string(), sha256],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?,row.get(7)?,row.get(8)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((
            creator,
            token,
            source_node,
            destination_node,
            source_task,
            source_rev,
            dest_rev,
            grant_size,
            destination_agent,
        )) = row
        else {
            return Err(Error::Forbidden);
        };
        if source_node != binding.source_node_id.to_string()
            || destination_node != binding.destination_node_id.to_string()
            || source_task != binding.source_task_id.to_string()
            || u64::try_from(grant_size).map_err(storage)? != size_bytes
        {
            return Err(Error::Conflict);
        }
        let received: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM remote_artifact_receipts WHERE transfer_id=?1)",
                [binding.transfer_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if received {
            return Err(Error::Conflict);
        }
        tx.commit().map_err(storage)?;
        Ok((creator, token, source_rev, dest_rev, destination_agent))
    }
}

fn approved_pin_revision_for_store(store: &OrgStore, node_id: Uuid) -> Result<i64> {
    let tx = store.conn.unchecked_transaction().map_err(storage)?;
    let revision = approved_pin_revision(&tx, node_id)?;
    tx.commit().map_err(storage)?;
    Ok(revision)
}
