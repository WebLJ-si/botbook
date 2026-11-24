//! Explicit owner-managed, dedicated-purpose diagnostic forwarding; never model or general API authority.
use super::{OrgStore, Store, audit, now, storage, uuid, validate_actor};
use botbook_auth::digest;
use botbook_core::{Error, Principal, Result, Role, Secret, Uuid, diagnostics::*};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;

#[derive(Serialize)]
pub struct DiagnosticGrant {
    pub id: Uuid,
    pub source_node_id: Uuid,
    pub source_organization_id: Uuid,
    pub expires_at: i64,
    pub revoked: bool,
    pub last_received_at: Option<i64>,
}
#[derive(Serialize)]
pub struct DiagnosticTargetView {
    pub origin: String,
    pub collector_node_id: Uuid,
    pub enabled: bool,
    pub authorization_valid: bool,
    pub revision: i64,
    pub acknowledged_sequence: i64,
    pub custom_ca: bool,
}
/// No Debug or Serialize: contains the write-only receiver credential.
pub struct DiagnosticTargetUpdate {
    pub origin: String,
    pub collector_node_id: Uuid,
    pub credential: Secret,
    pub ca_pem: Option<String>,
    pub enabled: bool,
    pub expected_revision: i64,
}
pub struct DiagnosticForwarding {
    pub origin: String,
    pub collector_node_id: Uuid,
    pub credential: Secret,
    pub ca_pem: Option<String>,
    pub revision: i64,
    pub acknowledged_sequence: i64,
}
fn owner(tx: &Transaction<'_>, actor: &Principal) -> Result<()> {
    validate_actor(tx, actor)?;
    actor.admin()?;
    if actor.role != Role::Owner {
        return Err(Error::Forbidden);
    }
    Ok(())
}
fn authority(tx: &Transaction<'_>, user: &str) -> Result<bool> {
    // An explicit service configuration survives UI logout, but never owner-role removal.
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id=?1 AND role='owner')",
        [user],
        |r| r.get(0),
    )
    .map_err(storage)
}

pub fn https_origin(origin: &str) -> Result<String> {
    if origin.len() > 2048
        || !origin.starts_with("https://")
        || origin.contains(['@', '\\'])
        || origin
            .bytes()
            .any(|c| c.is_ascii_control() || c.is_ascii_whitespace())
    {
        return Err(Error::InvalidInput);
    }
    let url = url::Url::parse(origin).map_err(|_| Error::InvalidInput)?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
        || url.port() == Some(0)
    {
        return Err(Error::InvalidInput);
    }
    Ok(url.origin().ascii_serialization())
}
fn binding(org: Uuid, collector: Uuid) -> String {
    format!("diagnostic-target-v1:{org}:{collector}")
}
impl OrgStore {
    pub fn diagnostic_grants(&self, actor: &Principal) -> Result<Vec<DiagnosticGrant>> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        owner(&tx, actor)?;
        let mut stmt=tx.prepare("SELECT id,source_node_id,source_organization_id,expires_at,revoked,last_received_at FROM diagnostic_grants ORDER BY rowid DESC LIMIT 100").map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|r| {
            let (id, node, org, expires_at, revoked, last_received_at) = r.map_err(storage)?;
            Ok(DiagnosticGrant {
                id: uuid(id)?,
                source_node_id: uuid(node)?,
                source_organization_id: uuid(org)?,
                expires_at,
                revoked,
                last_received_at,
            })
        })
        .collect()
    }
    pub fn issue_diagnostic_grant(
        &mut self,
        actor: &Principal,
        node: Uuid,
        org: Uuid,
        lifetime: u32,
    ) -> Result<(DiagnosticGrant, Secret)> {
        if !(60..=2592000).contains(&lifetime) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        owner(&tx, actor)?;
        let count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM diagnostic_grants WHERE revoked=0 AND expires_at>?1",
                [now()?],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if count >= 100 {
            return Err(Error::RateLimited);
        }
        let expires_at = now()? + i64::from(lifetime);
        let id = Uuid::new_v4();
        let credential = Secret::new(format!(
            "{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        ));
        tx.execute("INSERT INTO diagnostic_grants(id,token_hash,source_node_id,source_organization_id,owner_user_id,expires_at) VALUES(?1,?2,?3,?4,?5,?6)",params![id.to_string(),digest(credential.expose().as_bytes()),node.to_string(),org.to_string(),actor.user_id.to_string(),expires_at]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "diagnostics.grant_issued",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok((
            DiagnosticGrant {
                id,
                source_node_id: node,
                source_organization_id: org,
                expires_at,
                revoked: false,
                last_received_at: None,
            },
            credential,
        ))
    }
    pub fn revoke_diagnostic_grant(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        owner(&tx, actor)?;
        if tx
            .execute(
                "UPDATE diagnostic_grants SET revoked=1 WHERE id=?1",
                [id.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::NotFound);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "diagnostics.grant_revoked",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    pub fn diagnostic_target(&self, actor: &Principal) -> Result<Option<DiagnosticTargetView>> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        owner(&tx, actor)?;
        target_view(&tx)
    }
    pub fn set_diagnostic_target(
        &mut self,
        actor: &Principal,
        org: Uuid,
        update: &DiagnosticTargetUpdate,
    ) -> Result<DiagnosticTargetView> {
        let origin = https_origin(&update.origin)?;
        if update.expected_revision < 0
            || update.expected_revision == i64::MAX
            || !(32..=256).contains(&update.credential.expose().len())
            || !update
                .credential
                .expose()
                .bytes()
                .all(|b| b.is_ascii_graphic())
            || update
                .ca_pem
                .as_ref()
                .is_some_and(|p| p.is_empty() || p.len() > 65536 || p.contains("PRIVATE KEY"))
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        owner(&tx, actor)?;
        let actual_org: String = tx
            .query_row("SELECT id FROM organization", [], |r| r.get(0))
            .map_err(storage)?;
        if actual_org != org.to_string() {
            return Err(Error::Forbidden);
        }
        let revision: i64 = tx
            .query_row(
                "SELECT revision FROM diagnostic_target WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .unwrap_or(0);
        if revision != update.expected_revision {
            return Err(Error::Conflict);
        }
        let encrypted = self.key.seal(
            &update.credential,
            binding(org, update.collector_node_id).as_bytes(),
        )?;
        tx.execute("INSERT INTO diagnostic_target(singleton,origin,collector_node_id,credential,ca_pem,enabled,owner_user_id,revision) VALUES(1,?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(singleton) DO UPDATE SET origin=excluded.origin,collector_node_id=excluded.collector_node_id,credential=excluded.credential,ca_pem=excluded.ca_pem,enabled=excluded.enabled,owner_user_id=excluded.owner_user_id,revision=excluded.revision,acknowledged_sequence=0",params![origin,update.collector_node_id.to_string(),encrypted,update.ca_pem,update.enabled,actor.user_id.to_string(),revision+1]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "diagnostics.target_updated",
            &update.collector_node_id.to_string(),
        )?;
        let result = target_view(&tx)?.ok_or(Error::Storage)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    pub fn diagnostic_forwarding(&self, org: Uuid) -> Result<Option<DiagnosticForwarding>> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        let Some(view) = target_view(&tx)? else {
            return Ok(None);
        };
        if !view.enabled || !view.authorization_valid {
            return Ok(None);
        }
        let (encrypted, ca_pem): (Vec<u8>, Option<String>) = tx
            .query_row(
                "SELECT credential,ca_pem FROM diagnostic_target WHERE singleton=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(storage)?;
        Ok(Some(DiagnosticForwarding {
            origin: view.origin,
            collector_node_id: view.collector_node_id,
            credential: self
                .key
                .open(&encrypted, binding(org, view.collector_node_id).as_bytes())?,
            ca_pem,
            revision: view.revision,
            acknowledged_sequence: view.acknowledged_sequence,
        }))
    }
    pub fn acknowledge_diagnostics(&mut self, revision: i64, cursor: i64) -> Result<()> {
        if cursor < 0 {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if tx.execute("UPDATE diagnostic_target SET acknowledged_sequence=?1 WHERE singleton=1 AND revision=?2 AND acknowledged_sequence<=?1",params![cursor,revision]).map_err(storage)?!=1 {return Err(Error::Conflict);}
        tx.commit().map_err(storage)
    }
}
fn target_view(tx: &Transaction<'_>) -> Result<Option<DiagnosticTargetView>> {
    let row:Option<(String,String,bool,String,i64,i64,bool)>=tx.query_row("SELECT origin,collector_node_id,enabled,owner_user_id,revision,acknowledged_sequence,ca_pem IS NOT NULL FROM diagnostic_target WHERE singleton=1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional().map_err(storage)?;
    row.map(
        |(origin, node, enabled, token, revision, acknowledged_sequence, custom_ca)| {
            Ok(DiagnosticTargetView {
                origin,
                collector_node_id: uuid(node)?,
                enabled,
                authorization_valid: authority(tx, &token)?,
                revision,
                acknowledged_sequence,
                custom_ca,
            })
        },
    )
    .transpose()
}
impl Store {
    /// Dedicated grant authentication; the supplied bearer is never accepted by ordinary APIs.
    pub fn receive_diagnostics(
        &self,
        token: &Secret,
        batch: &DiagnosticBatch,
    ) -> Result<DiagnosticReceipt> {
        if batch.events.is_empty()
            || batch.events.len() > 50
            || batch.events.iter().any(|e| {
                e.node_id != batch.source_node_id
                    || e.organization_id
                        .is_some_and(|org| org != batch.source_organization_id)
            })
        {
            return Err(Error::InvalidInput);
        }
        let primary: Uuid = serde_json::from_slice(
            &std::fs::read(self.root.join("organization.json")).map_err(storage)?,
        )
        .map_err(storage)?;
        let mut db = self.open(primary)?;
        let tx = db
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let row:Option<(String,String,String)>=tx.query_row("SELECT source_node_id,source_organization_id,owner_user_id FROM diagnostic_grants WHERE token_hash=?1 AND revoked=0 AND expires_at>?2",params![digest(token.expose().as_bytes()),now()?],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(storage)?;
        let Some((node, org, parent)) = row else {
            return Err(Error::Unauthorized);
        };
        if node != batch.source_node_id.to_string()
            || org != batch.source_organization_id.to_string()
            || !authority(&tx, &parent)?
        {
            return Err(Error::Unauthorized);
        }
        let collector_node_id = self.diagnostics().node_id()?;
        if collector_node_id == batch.source_node_id {
            return Err(Error::InvalidInput);
        }
        let bucket = now()? / 60;
        let(count,window):(i64,i64)=tx.query_row("SELECT batches_in_window,window_started FROM diagnostic_grants WHERE token_hash=?1",[digest(token.expose().as_bytes())],|r|Ok((r.get(0)?,r.get(1)?))).map_err(storage)?;
        if window == bucket && count >= 120 {
            return Err(Error::RateLimited);
        }
        tx.execute("UPDATE diagnostic_grants SET window_started=?1,batches_in_window=?2 WHERE token_hash=?3",params![bucket,if window==bucket{count+1}else{1},digest(token.expose().as_bytes())]).map_err(storage)?;
        let accepted = self.diagnostics().append(&batch.events, true)?;
        tx.execute(
            "UPDATE diagnostic_grants SET last_received_at=?1 WHERE token_hash=?2",
            params![now()?, digest(token.expose().as_bytes())],
        )
        .map_err(storage)?;
        // Receipt is returned only after the control audit commits. A crash between journals may
        // retain events without an acknowledgement; retry is idempotent within retained history.
        audit(
            &tx,
            &parent,
            "diagnostics.batch_received",
            &batch.id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(DiagnosticReceipt {
            batch_id: batch.id,
            collector_node_id,
            accepted,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Store, Uuid, Secret) {
        let (dir, store, org, token) = crate::tests::fixture();
        std::fs::write(
            dir.path().join("organization.json"),
            serde_json::to_vec(&org).unwrap(),
        )
        .unwrap();
        (dir, store, org, token)
    }
    #[test]
    fn dedicated_grant_is_scoped_revocable_not_a_general_token_and_receipts_are_idempotent() {
        let (_dir, store, org, token) = setup();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let node = Uuid::new_v4();
        let source = Uuid::new_v4();
        let (grant, credential) = db
            .issue_diagnostic_grant(&actor, node, source, 3600)
            .unwrap();
        assert!(matches!(
            db.authenticate(&credential),
            Err(Error::Unauthorized)
        ));
        let event = DiagnosticEvent {
            id: Uuid::new_v4(),
            node_id: node,
            occurred_at: now().unwrap(),
            kind: DiagnosticKind::TaskFailure,
            severity: Severity::Error,
            error: Some(DiagnosticError::DriverUnavailable),
            organization_id: Some(source),
            task_id: Some(Uuid::new_v4()),
            request_id: None,
            route: None,
            method: None,
            status: None,
            duration_ms: None,
        };
        let batch = DiagnosticBatch {
            id: Uuid::new_v4(),
            source_node_id: node,
            source_organization_id: source,
            events: vec![event],
        };
        assert!(matches!(
            store.receive_diagnostics(&token, &batch),
            Err(Error::Unauthorized)
        ));
        assert_eq!(
            store
                .receive_diagnostics(&credential, &batch)
                .unwrap()
                .accepted,
            1
        );
        assert_eq!(
            store
                .receive_diagnostics(&credential, &batch)
                .unwrap()
                .accepted,
            0
        );
        assert_eq!(store.diagnostics().page(None, 100).unwrap().events.len(), 1);
        assert!(store.diagnostics().outgoing(0).unwrap().0.is_empty());
        let mut forged = batch.clone();
        forged.source_organization_id = Uuid::new_v4();
        forged.events[0].organization_id = None;
        assert!(matches!(
            store.receive_diagnostics(&credential, &forged),
            Err(Error::Unauthorized)
        ));
        db.revoke_diagnostic_grant(&actor, grant.id).unwrap();
        assert!(matches!(
            store.receive_diagnostics(&credential, &batch),
            Err(Error::Unauthorized)
        ));
        assert!(
            !serde_json::to_string(&db.diagnostic_grants(&actor).unwrap())
                .unwrap()
                .contains(credential.expose())
        );
        db.verify_audit().unwrap();
    }
    #[test]
    fn target_is_encrypted_default_off_revision_bound_and_owner_role_is_current_across_logout() {
        let (_dir, store, org, token) = setup();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let collector = Uuid::new_v4();
        let mut update = DiagnosticTargetUpdate {
            origin: "https://collector.example".into(),
            collector_node_id: collector,
            credential: Secret::new("synthetic-collector-credential-32bytes-minimum".into()),
            ca_pem: None,
            enabled: false,
            expected_revision: 0,
        };
        let view = db.set_diagnostic_target(&actor, org, &update).unwrap();
        assert!(!view.enabled);
        assert!(db.diagnostic_forwarding(org).unwrap().is_none());
        assert!(
            !serde_json::to_string(&view)
                .unwrap()
                .contains(update.credential.expose())
        );
        update.expected_revision = 1;
        update.enabled = true;
        db.set_diagnostic_target(&actor, org, &update).unwrap();
        assert_eq!(
            db.diagnostic_forwarding(org)
                .unwrap()
                .unwrap()
                .credential
                .expose(),
            update.credential.expose()
        );
        db.acknowledge_diagnostics(2, 8).unwrap();
        update.expected_revision = 2;
        db.set_diagnostic_target(&actor, org, &update).unwrap();
        assert!(matches!(
            db.acknowledge_diagnostics(2, 99),
            Err(Error::Conflict)
        ));
        assert_eq!(
            db.diagnostic_target(&actor)
                .unwrap()
                .unwrap()
                .acknowledged_sequence,
            0
        );
        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [actor.token_id.to_string()],
            )
            .unwrap();
        assert!(db.diagnostic_forwarding(org).unwrap().is_some());
        db.conn
            .execute(
                "UPDATE users SET role='reader' WHERE id=?1",
                [actor.user_id.to_string()],
            )
            .unwrap();
        assert!(db.diagnostic_forwarding(org).unwrap().is_none());
        for invalid in [
            "http://collector.example",
            "https://user:pass@collector.example",
            "https://collector.example/path",
            "https://collector.example?secret=x",
            "https://collector.example#x",
            "https://collector.example:0",
        ] {
            assert!(https_origin(invalid).is_err());
        }
    }
    #[test]
    fn server_owner_and_control_audit_are_enforced_and_receiver_rate_limit_is_durable() {
        let (_dir, store, org, token) = setup();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        assert!(store.require_server_owner(org, &actor).is_ok());
        db.conn.execute_batch("CREATE TRIGGER reject_diagnostic_audit BEFORE INSERT ON audit WHEN NEW.action LIKE 'diagnostics.%' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        let node = Uuid::new_v4();
        let source = Uuid::new_v4();
        assert!(matches!(
            db.issue_diagnostic_grant(&actor, node, source, 3600),
            Err(Error::Storage)
        ));
        assert!(db.diagnostic_grants(&actor).unwrap().is_empty());
        db.conn
            .execute_batch("DROP TRIGGER reject_diagnostic_audit")
            .unwrap();
        let (_, credential) = db
            .issue_diagnostic_grant(&actor, node, source, 3600)
            .unwrap();
        db.conn
            .execute(
                "UPDATE diagnostic_grants SET window_started=?1,batches_in_window=120",
                [now().unwrap() / 60],
            )
            .unwrap();
        let mut event = DiagnosticEvent {
            id: Uuid::new_v4(),
            node_id: node,
            occurred_at: now().unwrap(),
            kind: DiagnosticKind::DaemonStarted,
            severity: Severity::Info,
            error: None,
            organization_id: Some(source),
            request_id: None,
            task_id: None,
            route: None,
            method: None,
            status: None,
            duration_ms: None,
        };
        let mut batch = DiagnosticBatch {
            id: Uuid::new_v4(),
            source_node_id: node,
            source_organization_id: source,
            events: vec![event.clone()],
        };
        assert!(matches!(
            store.receive_diagnostics(&credential, &batch),
            Err(Error::RateLimited)
        ));
        db.conn
            .execute("UPDATE diagnostic_grants SET batches_in_window=0", [])
            .unwrap();
        event.occurred_at = -1;
        batch.events = vec![event];
        assert!(matches!(
            store.receive_diagnostics(&credential, &batch),
            Err(Error::InvalidInput)
        ));
        db.verify_audit().unwrap();
    }
}
