//! Bounded, organization-local, content-addressed artifact blobs.
//!
//! This is a storage primitive only. Callers must authorize the recipient and
//! decide which task/agent may receive an artifact before sharing its digest.
use super::{OrgStore, audit, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::TransactionBehavior;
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
    pub recipient_agent_id: Uuid,
}

fn digest(bytes: &[u8]) -> String {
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

    /// Record a same-organization handoff by content address to an existing agent.
    /// The receiving agent is validated against this organization before the
    /// audited transfer record is committed; bytes remain in the shared blob.
    pub fn record_artifact_handoff(
        &mut self,
        actor: &Principal,
        hash: &str,
        recipient_agent_id: Uuid,
    ) -> Result<ArtifactTransfer> {
        actor.write()?;
        validate_digest(hash)?;
        let root = self.folder.join("artifacts");
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                [recipient_agent_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let bytes = read_verified(&blob_path(&root, hash), hash)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "artifact.transferred",
            &format!("{hash}:{recipient_agent_id}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(ArtifactTransfer {
            artifact: ArtifactRef {
                sha256: hash.to_owned(),
                size_bytes: bytes.len() as u64,
            },
            recipient_agent_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{Role, Scope, Secret, Uuid};
    use tempfile::tempdir;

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
        let bytes = b"report from agent B";
        let artifact = org.put_artifact(&actor, bytes).unwrap();
        assert_eq!(artifact.sha256, digest(bytes));
        assert_eq!(org.read_artifact(&actor, &artifact.sha256).unwrap(), bytes);
        let agent_id: String = org
            .conn
            .query_row("SELECT id FROM agents LIMIT 1", [], |row| row.get(0))
            .unwrap();
        let transfer = org
            .record_artifact_handoff(
                &actor,
                &artifact.sha256,
                Uuid::parse_str(&agent_id).unwrap(),
            )
            .unwrap();
        assert_eq!(transfer.artifact, artifact);
        assert_eq!(org.verify_audit().unwrap(), 3);

        assert!(org.read_artifact(&actor, "../store.sqlite").is_err());
        assert!(
            org.put_artifact(&actor, &vec![0; MAX_ARTIFACT_BYTES + 1])
                .is_err()
        );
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
}
