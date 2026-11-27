//! Bounded, organization-local, content-addressed artifact blobs.
//!
//! This is a storage primitive only. Callers must authorize the recipient and
//! decide which task/agent may receive an artifact before sharing its digest.
use super::{OrgStore, audit, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// Hard limit for one artifact, keeping this API safe for in-memory uploads.
pub const MAX_ARTIFACT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArtifactRef {
    /// Lowercase hexadecimal SHA-256 digest.
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArtifactTransfer {
    pub artifact: ArtifactRef,
    pub recipient_task_id: Uuid,
    pub recipient_agent_id: Uuid,
}

pub(super) fn digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut encoded = String::with_capacity(64);
    for byte in digest {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn validate_digest(value: &str) -> Result<()> {
    if value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err(Error::InvalidInput)
    }
}

fn private_directory(path: &Path) -> Result<()> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && !metadata.file_type().is_dir()
    {
        return Err(Error::Storage);
    }
    fs::create_dir_all(path).map_err(storage)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(storage)?;
    }
    Ok(())
}

fn blob_path(root: &Path, digest: &str) -> PathBuf {
    root.join(&digest[..2]).join(digest)
}

fn read_verified(path: &Path, expected_digest: &str) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).map_err(storage)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_ARTIFACT_BYTES as u64 {
        return Err(Error::Storage);
    }
    let file = File::open(path).map_err(storage)?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take((MAX_ARTIFACT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(storage)?;
    if bytes.len() > MAX_ARTIFACT_BYTES || digest(&bytes) != expected_digest {
        return Err(Error::Storage);
    }
    Ok(bytes)
}

impl OrgStore {
    /// Store an artifact beneath this organization's DATA_DIR folder.
    /// The caller identity and digest are recorded in the audit chain.
    pub fn put_artifact(&mut self, actor: &Principal, bytes: &[u8]) -> Result<ArtifactRef> {
        actor.write()?;
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(Error::InvalidInput);
        }
        let hash = digest(bytes);
        let root = self.folder.join("artifacts");
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        private_directory(&root)?;
        let path = blob_path(&root, &hash);
        private_directory(path.parent().ok_or(Error::Storage)?)?;

        if path.exists() {
            let existing = read_verified(&path, &hash)?;
            if existing != bytes {
                return Err(Error::Storage);
            }
        } else {
            // Publish a complete file atomically. A crash before rename leaves
            // only an unreferenced private temporary file, never a partial blob.
            let temp = path.with_extension(format!("tmp-{}", botbook_core::Uuid::new_v4()));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temp).map_err(storage)?;
            let write_result = file.write_all(bytes).and_then(|()| file.sync_all());
            if let Err(error) = write_result {
                let _ = fs::remove_file(&temp);
                return Err(storage(error));
            }
            if let Err(error) = fs::rename(&temp, &path) {
                let _ = fs::remove_file(&temp);
                // A concurrent writer may have published the identical digest.
                if path.exists() && read_verified(&path, &hash)? == bytes {
                    // The final content is verified below and audited normally.
                } else {
                    return Err(storage(error));
                }
            }
            read_verified(&path, &hash)?;
        }

        audit(&tx, &actor.user_id.to_string(), "artifact.stored", &hash)?;
        tx.commit().map_err(storage)?;
        Ok(ArtifactRef {
            sha256: hash,
            size_bytes: bytes.len() as u64,
        })
    }

    /// Read and re-hash a blob. Until recipient ACLs exist, only admins may read it.
    pub fn read_artifact(&self, actor: &Principal, hash: &str) -> Result<Vec<u8>> {
        actor.admin()?;
        validate_digest(hash)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        tx.commit().map_err(storage)?;
        let root = self.folder.join("artifacts");
        read_verified(&blob_path(&root, hash), hash)
    }

    /// Grant a content-addressed artifact from one running room task to a
    /// specific task assigned to another agent in that room.
    pub fn grant_artifact_to_task(
        &mut self,
        actor: &Principal,
        sender_task_id: Uuid,
        recipient_task_id: Uuid,
        hash: &str,
    ) -> Result<ArtifactTransfer> {
        actor.write()?;
        validate_digest(hash)?;
        let root = self.folder.join("artifacts");
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let sender = transfer_sender(&tx, sender_task_id, true)?.ok_or(Error::Forbidden)?;
        let recipient = transfer_recipient(&tx, recipient_task_id, sender_task_id, false)?
            .ok_or(Error::Forbidden)?;
        if sender.room_id != recipient.room_id || sender.agent_id == recipient.agent_id {
            return Err(Error::Forbidden);
        }
        authorize_transfer_actor(actor, &sender)?;
        authorize_transfer_actor(actor, &recipient)?;
        super::collaboration::authorize_collaboration_task(&tx, sender_task_id)?;
        authorize_recipient_authority(&tx, recipient_task_id, sender_task_id, &recipient)?;
        let bytes = read_verified(&blob_path(&root, hash), hash)?;
        let existing: Option<(String, String)> = tx
            .query_row(
                "SELECT sender_task_id,recipient_agent_id FROM artifact_task_transfers WHERE sha256=?1 AND recipient_task_id=?2",
                params![hash, recipient_task_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((old_sender, old_recipient)) = existing {
            if old_sender != sender_task_id.to_string() || old_recipient != recipient.agent_id {
                return Err(Error::Conflict);
            }
        } else {
            tx.execute(
                "INSERT INTO artifact_task_transfers(sha256,size_bytes,sender_task_id,sender_agent_id,recipient_task_id,recipient_agent_id,room_id,granted_by,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![hash, i64::try_from(bytes.len()).map_err(storage)?, sender_task_id.to_string(), sender.agent_id, recipient_task_id.to_string(), recipient.agent_id, sender.room_id, actor.user_id.to_string(), super::now()?],
            )
            .map_err(storage)?;
            audit(
                &tx,
                &actor.user_id.to_string(),
                "artifact.transferred",
                &format!("{hash}:{sender_task_id}:{recipient_task_id}"),
            )?;
        }
        tx.commit().map_err(storage)?;
        Ok(ArtifactTransfer {
            artifact: ArtifactRef {
                sha256: hash.to_owned(),
                size_bytes: bytes.len() as u64,
            },
            recipient_task_id,
            recipient_agent_id: Uuid::parse_str(&recipient.agent_id).map_err(storage)?,
        })
    }

    /// Read a blob only while the exact granted recipient task is executing.
    pub fn read_artifact_for_task(
        &mut self,
        actor: &Principal,
        recipient_task_id: Uuid,
        hash: &str,
    ) -> Result<Vec<u8>> {
        actor.read(false)?;
        validate_digest(hash)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let grant: Option<(i64, String, String, String)> = tx
            .query_row(
                "SELECT size_bytes,sender_task_id,recipient_agent_id,room_id FROM artifact_task_transfers WHERE sha256=?1 AND recipient_task_id=?2",
                params![hash, recipient_task_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((expected_size, raw_sender_task, raw_recipient_agent, room_id)) = grant else {
            let remote: Option<(i64, String, String, String)> = tx
                .query_row(
                    "SELECT g.size_bytes,g.destination_agent_id,g.destination_created_by,g.destination_token_id FROM remote_artifact_grants g JOIN remote_artifact_receipts r ON r.transfer_id=g.transfer_id WHERE g.destination_task_id=?1 AND g.sha256=?2",
                    params![recipient_task_id.to_string(), hash],
                    |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
                )
                .optional()
                .map_err(storage)?;
            let Some((expected_size, expected_agent, expected_creator, expected_token)) = remote
            else {
                return Err(Error::Forbidden);
            };
            let current: Option<(String, String, String, String)> = tx
                .query_row(
                    "SELECT d.agent_id,d.authorization_token_id,t.created_by,t.state FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id JOIN tasks t ON t.id=d.task_id WHERE d.task_id=?1",
                    [recipient_task_id.to_string()],
                    |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
                )
                .optional()
                .map_err(storage)?;
            let Some((agent, token, creator, state)) = current else {
                return Err(Error::Forbidden);
            };
            if state != "running"
                || agent != expected_agent
                || creator != expected_creator
                || token != expected_token
                || creator != actor.user_id.to_string()
                || token != actor.token_id.to_string()
            {
                return Err(Error::Forbidden);
            }
            super::collaboration::authorize_collaboration_task(&tx, recipient_task_id)?;
            let bytes = read_verified(&blob_path(&self.folder.join("artifacts"), hash), hash)?;
            if u64::try_from(expected_size).map_err(storage)? != bytes.len() as u64 {
                return Err(Error::Storage);
            }
            audit(
                &tx,
                &actor.user_id.to_string(),
                "artifact.remote_read",
                &format!("{hash}:{recipient_task_id}"),
            )?;
            tx.commit().map_err(storage)?;
            return Ok(bytes);
        };
        let sender_task_id = Uuid::parse_str(&raw_sender_task).map_err(storage)?;
        let sender = transfer_sender(&tx, sender_task_id, false)?.ok_or(Error::Forbidden)?;
        let recipient = transfer_recipient(&tx, recipient_task_id, sender_task_id, true)?
            .ok_or(Error::Forbidden)?;
        if sender.room_id != room_id
            || recipient.room_id != room_id
            || recipient.agent_id != raw_recipient_agent
        {
            return Err(Error::Forbidden);
        }
        authorize_transfer_actor(actor, &sender)?;
        authorize_transfer_actor(actor, &recipient)?;
        super::collaboration::authorize_collaboration_task(&tx, sender_task_id)?;
        authorize_recipient_authority(&tx, recipient_task_id, sender_task_id, &recipient)?;
        let bytes = read_verified(&blob_path(&self.folder.join("artifacts"), hash), hash)?;
        if u64::try_from(expected_size).map_err(storage)? != bytes.len() as u64 {
            return Err(Error::Storage);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "artifact.read",
            &format!("{hash}:{recipient_task_id}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(bytes)
    }
}

struct TransferTask {
    room_id: String,
    agent_id: String,
    created_by: String,
    token_id: String,
}

fn transfer_sender(
    tx: &Transaction<'_>,
    task: Uuid,
    require_running: bool,
) -> Result<Option<TransferTask>> {
    let state_filter = if require_running {
        " AND t.state='running'"
    } else {
        ""
    };
    let sql = format!(
        "SELECT d.room_id,d.agent_id,t.created_by,d.authorization_token_id FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id JOIN tasks t ON t.id=d.task_id WHERE d.task_id=?1{state_filter}"
    );
    let row: Option<(String, String, String, String)> = tx
        .query_row(&sql, [task.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .optional()
        .map_err(storage)?;
    Ok(
        row.map(|(room_id, agent_id, created_by, token_id)| TransferTask {
            room_id,
            agent_id,
            created_by,
            token_id,
        }),
    )
}

fn transfer_recipient(
    tx: &Transaction<'_>,
    task: Uuid,
    sender_task: Uuid,
    require_running: bool,
) -> Result<Option<TransferTask>> {
    let state_filter = if require_running {
        "t.state='running'"
    } else {
        "t.state IN ('queued','awaiting_approval','running')"
    };
    let collaboration_sql = format!(
        "SELECT d.room_id,d.agent_id,t.created_by,d.authorization_token_id FROM collaboration_dispatch d JOIN collaboration_message_owners o ON o.task_id=d.task_id JOIN tasks t ON t.id=d.task_id WHERE d.task_id=?1 AND {state_filter}"
    );
    let collaboration_task: Option<(String, String, String, String)> = tx
        .query_row(&collaboration_sql, [task.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .optional()
        .map_err(storage)?;
    let row = if collaboration_task.is_some() {
        collaboration_task
    } else {
        let bus_sql = format!(
            "SELECT b.room_id,b.recipient_agent_id,t.created_by,d.authorization_token_id FROM agent_bus_requests b JOIN tasks t ON t.id=b.task_id JOIN collaboration_dispatch d ON d.task_id=b.sender_task_id JOIN collaboration_message_owners o ON o.task_id=d.task_id WHERE b.task_id=?1 AND b.sender_task_id=?2 AND {state_filter}"
        );
        tx.query_row(
            &bus_sql,
            params![task.to_string(), sender_task.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(storage)?
    };
    Ok(
        row.map(|(room_id, agent_id, created_by, token_id)| TransferTask {
            room_id,
            agent_id,
            created_by,
            token_id,
        }),
    )
}

fn authorize_transfer_actor(actor: &Principal, task: &TransferTask) -> Result<()> {
    if task.created_by != actor.user_id.to_string() || task.token_id != actor.token_id.to_string() {
        return Err(Error::Forbidden);
    }
    Ok(())
}

fn authorize_recipient_authority(
    tx: &Transaction<'_>,
    recipient_task: Uuid,
    sender_task: Uuid,
    recipient: &TransferTask,
) -> Result<()> {
    let collaboration: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM collaboration_dispatch WHERE task_id=?1)",
            [recipient_task.to_string()],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if collaboration {
        return super::collaboration::authorize_collaboration_task(tx, recipient_task);
    }
    let bus_request_active: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_bus_requests WHERE task_id=?1 AND sender_task_id=?2 AND state IN ('awaiting_approval','queued','delivering') AND deadline_at>?3)",
            params![recipient_task.to_string(), sender_task.to_string(), super::now()?],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if !bus_request_active {
        return Err(Error::Forbidden);
    }
    let room = Uuid::parse_str(&recipient.room_id).map_err(storage)?;
    let agent = Uuid::parse_str(&recipient.agent_id).map_err(storage)?;
    if !super::collaboration::member_agent(tx, room, agent)? {
        return Err(Error::Forbidden);
    }
    let Some(sender) = transfer_sender(tx, sender_task, false)? else {
        return Err(Error::Forbidden);
    };
    let sender_actor =
        super::collaboration::token_actor(tx, Uuid::parse_str(&sender.token_id).map_err(storage)?)?
            .filter(|actor| actor.user_id.to_string() == sender.created_by && actor.write().is_ok())
            .ok_or(Error::Forbidden)?;
    let Some((recipient_actor, profile, _paid)) =
        super::collaboration::execution_authority(tx, agent, &sender_actor)?
    else {
        return Err(Error::Forbidden);
    };
    if recipient_actor.user_id.to_string() != recipient.created_by
        || profile.to_string()
            != tx
                .query_row(
                    "SELECT profile_id FROM tasks WHERE id=?1",
                    [recipient_task.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .map_err(storage)?
    {
        return Err(Error::Forbidden);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{Principal, Role, Scope, Secret, TaskToolCall, TaskToolResult, Uuid};
    use tempfile::tempdir;

    fn room_tasks(org: &mut OrgStore, actor: &Principal) -> (Uuid, Uuid, Uuid, Uuid) {
        let sender_agent = org.agents(actor).unwrap()[0].id;
        let profile = org
            .create_profile(
                actor,
                "artifact-recipient",
                botbook_core::DriverKind::Mock,
                false,
            )
            .unwrap();
        let recipient_agent = org
            .create_agent(actor, "artifact-recipient", profile.id)
            .unwrap()
            .id;
        let room = org
            .create_group_room(actor, "artifact-room", &[sender_agent, recipient_agent])
            .unwrap();
        let mut policy = org.proactive_collaboration_policy(actor).unwrap();
        policy.enabled = true;
        policy.interval_seconds = 3600;
        policy.cooldown_seconds = 3600;
        policy.max_turns = 4;
        policy.max_tasks_per_hour = 16;
        org.set_proactive_collaboration_policy(actor, &policy)
            .unwrap();
        org.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=?1",
                [super::super::now().unwrap()],
            )
            .unwrap();
        let first = org
            .post_human_message(actor, room.id, "artifact-root-1", "First task", None)
            .unwrap();
        assert_eq!(org.dispatch_collaboration(None).unwrap(), 1);
        let first_task: String = org
            .conn
            .query_row(
                "SELECT task_id FROM collaboration_dispatch WHERE message_id=?1",
                [first.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let second = org
            .post_human_message(actor, room.id, "artifact-root-2", "Second task", None)
            .unwrap();
        assert_eq!(org.dispatch_collaboration(None).unwrap(), 1);
        let second_task: String = org
            .conn
            .query_row(
                "SELECT task_id FROM collaboration_dispatch WHERE message_id=?1",
                [second.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let first_agent: String = org
            .conn
            .query_row(
                "SELECT agent_id FROM collaboration_dispatch WHERE task_id=?1",
                [&first_task],
                |row| row.get(0),
            )
            .unwrap();
        let second_agent: String = org
            .conn
            .query_row(
                "SELECT agent_id FROM collaboration_dispatch WHERE task_id=?1",
                [&second_task],
                |row| row.get(0),
            )
            .unwrap();
        assert_ne!(first_agent, second_agent);
        (
            room.id,
            Uuid::parse_str(&first_task).unwrap(),
            Uuid::parse_str(&second_task).unwrap(),
            Uuid::parse_str(&second_agent).unwrap(),
        )
    }

    #[test]
    fn artifact_is_addressed_verified_bounded_and_audited() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "test org",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (room_id, sender_task, recipient_task, recipient_agent) = room_tasks(&mut org, &actor);
        assert_eq!(org.claim().unwrap().unwrap().id, sender_task);
        let bytes = b"report from agent B";
        let artifact = org.put_artifact(&actor, bytes).unwrap();
        assert_eq!(artifact.sha256, digest(bytes));
        assert_eq!(org.read_artifact(&actor, &artifact.sha256).unwrap(), bytes);
        assert!(matches!(
            org.read_artifact_for_task(&actor, recipient_task, &artifact.sha256),
            Err(Error::Forbidden)
        ));
        let transfer = org
            .grant_artifact_to_task(&actor, sender_task, recipient_task, &artifact.sha256)
            .unwrap();
        assert_eq!(transfer.artifact, artifact);
        assert_eq!(transfer.recipient_task_id, recipient_task);
        assert_eq!(transfer.recipient_agent_id, recipient_agent);
        let first_claim = org.claim().unwrap().unwrap();
        assert_eq!(first_claim.id, recipient_task);
        assert_eq!(
            org.read_artifact_for_task(&actor, recipient_task, &artifact.sha256)
                .unwrap(),
            bytes
        );
        assert!(matches!(
            org.read_artifact_for_task(&actor, sender_task, &artifact.sha256),
            Err(Error::Forbidden)
        ));
        let count: i64 = org
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_task_transfers", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);
        org.grant_artifact_to_task(&actor, sender_task, recipient_task, &artifact.sha256)
            .unwrap();
        let count: i64 = org
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_task_transfers", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);
        assert!(org.verify_audit().is_ok());

        drop(org);
        let mut org = store.open(org_id).unwrap();
        org.recover().unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, sender_task);
        assert_eq!(org.claim().unwrap().unwrap().id, recipient_task);
        assert_eq!(
            org.read_artifact_for_task(&actor, recipient_task, &artifact.sha256)
                .unwrap(),
            bytes,
            "task-bound transfer survives restart and is re-hashed on read"
        );
        let sender_agent: String = org
            .conn
            .query_row(
                "SELECT agent_id FROM collaboration_dispatch WHERE task_id=?1",
                [sender_task.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let room_revision = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| room.id == room_id)
            .unwrap()
            .revision;
        org.set_group_members(
            &actor,
            room_id,
            &[Uuid::parse_str(&sender_agent).unwrap()],
            room_revision,
        )
        .unwrap();
        assert!(matches!(
            org.read_artifact_for_task(&actor, recipient_task, &artifact.sha256),
            Err(Error::Forbidden)
        ));
        assert!(org.verify_audit().is_ok());

        assert!(org.read_artifact(&actor, "../store.sqlite").is_err());
        assert!(
            org.put_artifact(&actor, &vec![0; MAX_ARTIFACT_BYTES + 1])
                .is_err()
        );
    }

    #[test]
    fn remote_artifact_requires_exact_admin_grant_current_pins_and_single_receipt() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "remote artifact test",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (_room_id, source_task, destination_task, _agent) = room_tasks(&mut org, &actor);
        let source_node = Uuid::new_v4();
        let destination_node = Uuid::new_v4();
        org.enroll_node_certificate(&actor, source_node, &"a".repeat(64))
            .unwrap();
        org.enroll_node_certificate(&actor, destination_node, &"b".repeat(64))
            .unwrap();
        let bytes = b"explicitly granted remote artifact";
        let hash = digest(bytes);
        let transfer_id = Uuid::new_v4();
        assert_eq!(org.claim().unwrap().unwrap().id, source_task);
        assert_eq!(org.claim().unwrap().unwrap().id, destination_task);
        let mut member = actor.clone();
        member.role = Role::Member;
        assert!(matches!(
            org.grant_remote_artifact_to_task(
                &member,
                transfer_id,
                source_node,
                source_task,
                destination_node,
                destination_task,
                &hash,
                bytes.len() as u64,
            ),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            org.receive_remote_artifact_for_task(
                destination_task,
                transfer_id,
                source_node,
                destination_node,
                Uuid::new_v4(),
                &hash,
                bytes,
            ),
            Err(Error::Forbidden)
        ));
        let grant = org
            .grant_remote_artifact_to_task(
                &actor,
                transfer_id,
                source_node,
                source_task,
                destination_node,
                destination_task,
                &hash,
                bytes.len() as u64,
            )
            .unwrap();
        assert_eq!(grant.transfer_id, transfer_id);
        assert!(matches!(
            org.grant_remote_artifact_to_task(
                &actor,
                transfer_id,
                source_node,
                source_task,
                destination_node,
                destination_task,
                &hash,
                bytes.len() as u64,
            ),
            Err(Error::Conflict)
        ));
        let receipt = org
            .receive_remote_artifact_for_task(
                destination_task,
                transfer_id,
                source_node,
                destination_node,
                source_task,
                &hash,
                bytes,
            )
            .unwrap();
        assert_eq!(receipt.destination_task_id, destination_task);
        assert_eq!(
            org.read_artifact_for_task(&actor, destination_task, &hash)
                .unwrap(),
            bytes
        );
        assert!(matches!(
            org.receive_remote_artifact_for_task(
                destination_task,
                transfer_id,
                source_node,
                destination_node,
                source_task,
                &hash,
                bytes,
            ),
            Err(Error::Conflict)
        ));
        let stale_transfer = Uuid::new_v4();
        org.grant_remote_artifact_to_task(
            &actor,
            stale_transfer,
            source_node,
            source_task,
            destination_node,
            destination_task,
            &hash,
            bytes.len() as u64,
        )
        .unwrap();
        assert!(matches!(
            org.grant_remote_artifact_to_task(
                &actor,
                stale_transfer,
                source_node,
                source_task,
                destination_node,
                destination_task,
                &hash,
                bytes.len() as u64,
            ),
            Err(Error::Conflict)
        ));
        org.rotate_node_certificate(&actor, source_node, &"c".repeat(64), 1)
            .unwrap();
        assert!(matches!(
            org.receive_remote_artifact_for_task(
                destination_task,
                stale_transfer,
                source_node,
                destination_node,
                source_task,
                &hash,
                bytes,
            ),
            Err(Error::Forbidden)
        ));
        assert!(org.verify_audit().is_ok());
    }

    #[test]
    fn artifact_corruption_and_ungranted_reads_fail_closed() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "test org",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let artifact = org.put_artifact(&actor, b"content").unwrap();
        fs::write(
            blob_path(&org.folder.join("artifacts"), &artifact.sha256),
            b"tampered",
        )
        .unwrap();
        assert!(matches!(
            org.read_artifact(&actor, &artifact.sha256),
            Err(Error::Storage)
        ));

        let reader = Principal {
            user_id: actor.user_id,
            role: Role::Reader,
            scope: Scope::Read,
            token_id: Uuid::new_v4(),
        };
        assert!(matches!(
            org.put_artifact(&reader, b"blocked"),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            org.read_artifact(&reader, &artifact.sha256),
            Err(Error::Forbidden)
        ));
        let guest = Principal {
            user_id: actor.user_id,
            role: Role::Guest,
            scope: Scope::Read,
            token_id: Uuid::new_v4(),
        };
        assert!(matches!(
            org.read_artifact(&guest, &artifact.sha256),
            Err(Error::Forbidden)
        ));
    }

    #[test]
    fn typed_task_tools_are_task_scoped_and_stop_bus_ping_pong() {
        let directory = tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "test org",
                "owner",
                &Secret::new("correct horse battery staple".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let (_room, sender, other_root, recipient_agent) = room_tasks(&mut org, &actor);
        let sender_agent = Uuid::parse_str(
            &org.conn
                .query_row(
                    "SELECT agent_id FROM tasks WHERE id=?1",
                    [sender.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
        )
        .unwrap();
        org.set_lead_delegation_permissions(
            &actor,
            &botbook_core::collaboration::LeadDelegationPermissions {
                lead_agent_id: sender_agent,
                allow_create: false,
                allow_remove: false,
                allow_call: true,
                max_children: 0,
                revision: 0,
            },
        )
        .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, sender);
        assert_eq!(
            org.task_tool_access(sender).unwrap(),
            botbook_core::TaskToolAccess::CollaborationOwner
        );

        let bytes = b"typed host tool artifact".to_vec();
        let TaskToolResult::ArtifactPublished { sha256, size_bytes } = org
            .execute_task_tool(
                sender,
                TaskToolCall::PublishArtifact {
                    bytes: bytes.clone(),
                },
            )
            .unwrap()
        else {
            panic!("unexpected tool result");
        };
        assert_eq!(size_bytes, bytes.len() as u64);
        assert!(matches!(
            org.execute_task_tool(
                sender,
                TaskToolCall::ReadArtifact {
                    sha256: sha256.clone(),
                },
            ),
            Err(Error::Forbidden)
        ));

        let TaskToolResult::RequestQueued { recipient_task_id } = org
            .execute_task_tool(
                sender,
                TaskToolCall::SendRequest {
                    recipient_agent_id: recipient_agent,
                    idempotency_key: "tool-request-1".into(),
                    request: serde_json::json!({"kind":"inspect","sha256":sha256}),
                    ttl_seconds: 120,
                },
            )
            .unwrap()
        else {
            panic!("unexpected tool result");
        };
        let TaskToolResult::ArtifactGranted { .. } = org
            .execute_task_tool(
                sender,
                TaskToolCall::GrantArtifact {
                    recipient_task_id,
                    sha256: sha256.clone(),
                },
            )
            .unwrap()
        else {
            panic!("unexpected tool result");
        };
        assert!(matches!(
            org.execute_task_tool(
                sender,
                TaskToolCall::SendRequest {
                    recipient_agent_id: recipient_agent,
                    idempotency_key: "tool-request-2".into(),
                    request: serde_json::json!({"kind":"ping"}),
                    ttl_seconds: 120,
                },
            ),
            Err(Error::RateLimited)
        ));
        org.complete(sender, "A queued a request and granted its artifact")
            .unwrap();

        assert_eq!(org.claim().unwrap().unwrap().id, other_root);
        org.complete(other_root, "the independent room owner finished")
            .unwrap();

        let recipient = org.claim().unwrap().unwrap();
        assert_eq!(recipient.id, recipient_task_id);
        assert_eq!(
            org.task_tool_access(recipient_task_id).unwrap(),
            botbook_core::TaskToolAccess::BusRecipient
        );
        let TaskToolResult::ArtifactRead {
            sha256: read_hash,
            bytes: read_bytes,
        } = org
            .execute_task_tool(
                recipient_task_id,
                TaskToolCall::ReadArtifact {
                    sha256: sha256.clone(),
                },
            )
            .unwrap()
        else {
            panic!("unexpected tool result");
        };
        assert_eq!(read_hash, sha256);
        assert_eq!(read_bytes, bytes);
        assert!(matches!(
            org.execute_task_tool(
                recipient_task_id,
                TaskToolCall::SendRequest {
                    recipient_agent_id: recipient_agent,
                    idempotency_key: "ping-pong".into(),
                    request: serde_json::json!({"kind":"ping"}),
                    ttl_seconds: 120,
                },
            ),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            org.execute_task_tool(
                recipient_task_id,
                TaskToolCall::PublishArtifact {
                    bytes: b"recipient upload is not authorized".to_vec(),
                },
            ),
            Err(Error::Forbidden)
        ));
        org.complete(recipient_task_id, r#"{"ok":true,"sha256":"done"}"#)
            .unwrap();
        let request = org
            .agent_bus_request(&actor, sender, "tool-request-1")
            .unwrap();
        assert_eq!(
            request.response,
            Some(serde_json::json!({"ok":true,"sha256":"done"}))
        );
    }
}
