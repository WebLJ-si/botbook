//! Audited organization-local approval state for future remote-desktop transport.
//!
//! This module records authorization metadata only. It cannot authenticate a
//! remote node or close an already established screen/input transport.

use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result, Uuid,
    remote_desktop::{
        RemoteDesktopControlGrant, RemoteDesktopNode, RemoteDesktopNodeState, RemoteDesktopSession,
        RemoteDesktopSessionState,
    },
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub const MAX_REMOTE_DESKTOP_SESSION_TTL_SECONDS: u32 = 3600;
pub const MAX_REMOTE_DESKTOP_CONTROL_TTL_SECONDS: u32 = 900;

type NodeRow = (
    String,
    String,
    String,
    i64,
    Option<String>,
    Option<i64>,
    i64,
);
type ControlGrantRow = (
    String,
    String,
    String,
    i64,
    i64,
    Option<String>,
    Option<i64>,
    i64,
);
type SessionRow = (
    String,
    String,
    String,
    String,
    i64,
    i64,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<i64>,
);

fn admin(tx: &Transaction<'_>, actor: &Principal) -> Result<()> {
    validate_actor(tx, actor)?;
    actor.admin()
}

fn organization_id(tx: &Transaction<'_>) -> Result<Uuid> {
    let value: String = tx
        .query_row("SELECT id FROM organization LIMIT 1", [], |row| row.get(0))
        .map_err(storage)?;
    uuid(value)
}

fn validate_label(value: &str) -> Result<&str> {
    let value = value.trim();
    if value.is_empty() || value.len() > 128 || value.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(value)
}

fn node(tx: &Transaction<'_>, id: Uuid) -> Result<RemoteDesktopNode> {
    let row: Option<NodeRow> = tx
        .query_row(
            "SELECT label,state,approved_by,approved_at,revoked_by,revoked_at,revision FROM remote_desktop_nodes WHERE id=?1",
            [id.to_string()],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?)),
        )
        .optional()
        .map_err(storage)?;
    let (label, state, approved_by, approved_at, revoked_by, revoked_at, revision) =
        row.ok_or(Error::NotFound)?;
    let state = match state.as_str() {
        "approved" => RemoteDesktopNodeState::Approved,
        "revoked" => RemoteDesktopNodeState::Revoked,
        _ => return Err(Error::Storage),
    };
    Ok(RemoteDesktopNode {
        id,
        organization_id: organization_id(tx)?,
        label,
        state,
        approved_by: uuid(approved_by)?,
        approved_at,
        revoked_by: revoked_by.map(uuid).transpose()?,
        revoked_at,
        revision,
    })
}

fn latest_control_grant(
    tx: &Transaction<'_>,
    session_id: Uuid,
) -> Result<Option<RemoteDesktopControlGrant>> {
    let organization_id = organization_id(tx)?;
    let row: Option<ControlGrantRow> = tx
        .query_row(
            "SELECT id,task_id,granted_by,granted_at,expires_at,revoked_by,revoked_at,revision FROM remote_desktop_control_grants WHERE session_id=?1 ORDER BY rowid DESC LIMIT 1",
            [session_id.to_string()],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?,row.get(7)?)),
        )
        .optional()
        .map_err(storage)?;
    row.map(
        |(id, task_id, granted_by, granted_at, expires_at, revoked_by, revoked_at, revision)| {
            Ok(RemoteDesktopControlGrant {
                id: uuid(id)?,
                organization_id,
                session_id,
                task_id: uuid(task_id)?,
                granted_by: uuid(granted_by)?,
                granted_at,
                expires_at,
                revoked_by: revoked_by.map(uuid).transpose()?,
                revoked_at,
                revision,
            })
        },
    )
    .transpose()
}

fn session(tx: &Transaction<'_>, id: Uuid, at: i64) -> Result<RemoteDesktopSession> {
    let row: Option<SessionRow> = tx
        .query_row(
            "SELECT task_id,node_id,requester_user_id,state,requested_at,expires_at,approved_by,approved_at,revoked_by,revoked_at FROM remote_desktop_sessions WHERE id=?1",
            [id.to_string()],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?,row.get(7)?,row.get(8)?,row.get(9)?)),
        )
        .optional()
        .map_err(storage)?;
    let (
        task_id,
        node_id,
        requester_user_id,
        stored_state,
        requested_at,
        expires_at,
        approved_by,
        approved_at,
        revoked_by,
        revoked_at,
    ) = row.ok_or(Error::NotFound)?;
    let task_id = uuid(task_id)?;
    let task_row: Option<(String, String)> = tx
        .query_row(
            "SELECT created_by,state FROM tasks WHERE id=?1",
            [task_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((task_owner, task_state)) = task_row else {
        return Err(Error::Forbidden);
    };
    if task_owner != requester_user_id {
        return Err(Error::Forbidden);
    }
    let task_active = matches!(
        task_state.as_str(),
        "queued" | "running" | "awaiting_approval"
    );
    let node_id = uuid(node_id)?;
    let approved_node = node(tx, node_id)?.state == RemoteDesktopNodeState::Approved;
    let control_grant = latest_control_grant(tx, id)?;
    if control_grant
        .as_ref()
        .is_some_and(|grant| grant.task_id != task_id)
    {
        return Err(Error::Forbidden);
    }
    let stored_state = match stored_state.as_str() {
        "pending" => RemoteDesktopSessionState::Pending,
        "approved" => RemoteDesktopSessionState::Approved,
        "revoked" => RemoteDesktopSessionState::Revoked,
        _ => return Err(Error::Storage),
    };
    let state =
        if stored_state == RemoteDesktopSessionState::Revoked || !approved_node || !task_active {
            RemoteDesktopSessionState::Revoked
        } else if expires_at <= at {
            RemoteDesktopSessionState::Expired
        } else {
            stored_state
        };
    let view_allowed = state == RemoteDesktopSessionState::Approved;
    let input_allowed = view_allowed
        && control_grant
            .as_ref()
            .is_some_and(|grant| grant.revoked_at.is_none() && grant.expires_at > at);
    Ok(RemoteDesktopSession {
        id,
        organization_id: organization_id(tx)?,
        task_id,
        node_id,
        requester_user_id: uuid(requester_user_id)?,
        state,
        requested_at,
        expires_at,
        approved_by: approved_by.map(uuid).transpose()?,
        approved_at,
        revoked_by: revoked_by.map(uuid).transpose()?,
        revoked_at,
        control_grant,
        view_allowed,
        input_allowed,
    })
}

impl OrgStore {
    /// Audit a requested infrastructure action before issuing its external side effect.
    pub fn record_desktop_container_action(
        &mut self,
        actor: &Principal,
        target: &str,
        action: &str,
    ) -> Result<()> {
        actor.admin()?;
        if target.trim().is_empty()
            || target.len() > 200
            || target.chars().any(char::is_control)
            || !matches!(
                action,
                "create" | "start" | "stop" | "remove" | "expose" | "open"
            )
        {
            return Err(Error::InvalidInput);
        }
        // A new desktop is enrolled under this label, so refuse it before anything is created.
        if action == "create" {
            validate_label(target)?;
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            &format!("desktop_container.{action}_requested"),
            target,
        )?;
        tx.commit().map_err(storage)
    }

    /// An administrator explicitly enrolls a metadata-only opaque node ID.
    /// This does not authenticate a node connection or provision a transport.
    pub fn approve_remote_desktop_node(
        &mut self,
        actor: &Principal,
        label: &str,
    ) -> Result<RemoteDesktopNode> {
        let label = validate_label(label)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let at = now()?;
        let id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO remote_desktop_nodes(id,label,state,approved_by,approved_at) VALUES(?1,?2,'approved',?3,?4)",
            params![id.to_string(), label, actor.user_id.to_string(), at],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.node_approved",
            &id.to_string(),
        )?;
        let value = node(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    pub fn revoke_remote_desktop_node(
        &mut self,
        actor: &Principal,
        id: Uuid,
    ) -> Result<RemoteDesktopNode> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let current = node(&tx, id)?;
        if current.state == RemoteDesktopNodeState::Revoked {
            tx.commit().map_err(storage)?;
            return Ok(current);
        }
        let at = now()?;
        if tx.execute(
            "UPDATE remote_desktop_nodes SET state='revoked',revoked_by=?1,revoked_at=?2,revision=revision+1 WHERE id=?3 AND state='approved'",
            params![actor.user_id.to_string(), at, id.to_string()],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "UPDATE remote_desktop_control_grants SET revoked_by=?1,revoked_at=?2,revision=revision+1
             WHERE revoked_at IS NULL AND session_id IN (SELECT id FROM remote_desktop_sessions WHERE node_id=?3)",
            params![actor.user_id.to_string(), at, id.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "UPDATE remote_desktop_sessions SET state='revoked',revoked_by=?1,revoked_at=?2,revision=revision+1
             WHERE node_id=?3 AND state IN ('pending','approved')",
            params![actor.user_id.to_string(), at, id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.node_revoked",
            &id.to_string(),
        )?;
        let value = node(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Any current organization writer may request view access; requester
    /// identity is always derived from the authenticated principal.
    pub fn request_remote_desktop_session(
        &mut self,
        actor: &Principal,
        node_id: Uuid,
        task_id: Uuid,
        lifetime_seconds: u32,
    ) -> Result<RemoteDesktopSession> {
        if !(60..=MAX_REMOTE_DESKTOP_SESSION_TTL_SECONDS).contains(&lifetime_seconds) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        actor.write()?;
        let task_row: Option<(String, String)> = tx
            .query_row(
                "SELECT created_by,state FROM tasks WHERE id=?1",
                [task_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((task_owner, task_state)) = task_row else {
            return Err(Error::NotFound);
        };
        if task_owner != actor.user_id.to_string() {
            return Err(Error::NotFound);
        }
        if !matches!(
            task_state.as_str(),
            "queued" | "running" | "awaiting_approval"
        ) {
            return Err(Error::Conflict);
        }
        if node(&tx, node_id)?.state != RemoteDesktopNodeState::Approved {
            return Err(Error::Forbidden);
        }
        let at = now()?;
        let expires_at = at
            .checked_add(i64::from(lifetime_seconds))
            .ok_or(Error::InvalidInput)?;
        let id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO remote_desktop_sessions(id,task_id,node_id,requester_user_id,state,requested_at,expires_at) VALUES(?1,?2,?3,?4,'pending',?5,?6)",
            params![id.to_string(), task_id.to_string(), node_id.to_string(), actor.user_id.to_string(), at, expires_at],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.session_requested",
            &id.to_string(),
        )?;
        let value = session(&tx, id, at)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Operator approval changes a pending request to metadata-authorized
    /// view-only. It does not claim that a remote screen stream is connected.
    pub fn approve_remote_desktop_session(
        &mut self,
        actor: &Principal,
        id: Uuid,
    ) -> Result<RemoteDesktopSession> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let at = now()?;
        let current = session(&tx, id, at)?;
        if current.state != RemoteDesktopSessionState::Pending {
            return Err(Error::Conflict);
        }
        if current.expires_at <= at
            || node(&tx, current.node_id)?.state != RemoteDesktopNodeState::Approved
        {
            return Err(Error::Conflict);
        }
        if tx.execute(
            "UPDATE remote_desktop_sessions SET state='approved',approved_by=?1,approved_at=?2,revision=revision+1 WHERE id=?3 AND state='pending' AND expires_at>?2",
            params![actor.user_id.to_string(), at, id.to_string()],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.session_approved",
            &id.to_string(),
        )?;
        let value = session(&tx, id, at)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    pub fn grant_remote_desktop_control(
        &mut self,
        actor: &Principal,
        session_id: Uuid,
        lifetime_seconds: u32,
    ) -> Result<RemoteDesktopControlGrant> {
        if !(1..=MAX_REMOTE_DESKTOP_CONTROL_TTL_SECONDS).contains(&lifetime_seconds) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let at = now()?;
        let current = session(&tx, session_id, at)?;
        if current.state != RemoteDesktopSessionState::Approved || !current.view_allowed {
            return Err(Error::Conflict);
        }
        if latest_control_grant(&tx, session_id)?
            .is_some_and(|grant| grant.revoked_at.is_none() && grant.expires_at > at)
        {
            return Err(Error::Conflict);
        }
        let expires_at = at
            .checked_add(i64::from(lifetime_seconds))
            .filter(|expires| *expires <= current.expires_at)
            .ok_or(Error::InvalidInput)?;
        let id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO remote_desktop_control_grants(id,session_id,task_id,granted_by,granted_at,expires_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id.to_string(), session_id.to_string(), current.task_id.to_string(), actor.user_id.to_string(), at, expires_at],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.control_granted",
            &id.to_string(),
        )?;
        let value = latest_control_grant(&tx, session_id)?.ok_or(Error::Storage)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    pub fn revoke_remote_desktop_control(
        &mut self,
        actor: &Principal,
        session_id: Uuid,
        grant_id: Uuid,
        expected_revision: i64,
    ) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let at = now()?;
        let session_task_id: String = tx
            .query_row(
                "SELECT task_id FROM remote_desktop_sessions WHERE id=?1",
                [session_id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        let grant_scope: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT session_id,task_id,revision FROM remote_desktop_control_grants WHERE id=?1",
                [grant_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let (stored_session, stored_task, revision) = grant_scope.ok_or(Error::NotFound)?;
        if stored_session != session_id.to_string() || stored_task != session_task_id {
            return Err(Error::NotFound);
        }
        if revision != expected_revision {
            return Err(Error::Conflict);
        }
        let changed = tx.execute(
            "UPDATE remote_desktop_control_grants SET revoked_by=?1,revoked_at=?2,revision=revision+1 WHERE id=?3 AND session_id=?4 AND task_id=?5 AND revision=?6 AND revoked_at IS NULL",
            params![actor.user_id.to_string(), at, grant_id.to_string(), session_id.to_string(), session_task_id, expected_revision],
        ).map_err(storage)?;
        if changed != 1 {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.control_revoked",
            &grant_id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }

    pub fn revoke_remote_desktop_session(
        &mut self,
        actor: &Principal,
        id: Uuid,
    ) -> Result<RemoteDesktopSession> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let at = now()?;
        let stored_state: String = tx
            .query_row(
                "SELECT state FROM remote_desktop_sessions WHERE id=?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if stored_state == "revoked" {
            let current = session(&tx, id, at)?;
            tx.commit().map_err(storage)?;
            return Ok(current);
        }
        if tx.execute(
            "UPDATE remote_desktop_sessions SET state='revoked',revoked_by=?1,revoked_at=?2,revision=revision+1 WHERE id=?3 AND state IN ('pending','approved')",
            params![actor.user_id.to_string(), at, id.to_string()],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "UPDATE remote_desktop_control_grants SET revoked_by=?1,revoked_at=?2,revision=revision+1 WHERE session_id=?3 AND revoked_at IS NULL",
            params![actor.user_id.to_string(), at, id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "remote_desktop.session_revoked",
            &id.to_string(),
        )?;
        let value = session(&tx, id, at)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Return the requester's/admin's current metadata authorization. This is
    /// not a transport credential and must not be used before node mTLS exists.
    pub fn remote_desktop_session(
        &mut self,
        actor: &Principal,
        id: Uuid,
    ) -> Result<RemoteDesktopSession> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        actor.read(false)?;
        let value = session(&tx, id, now()?)?;
        if actor.role.can_admin() && actor.scope == botbook_core::Scope::Admin {
            // Current admin may inspect org-local session metadata.
        } else if value.requester_user_id != actor.user_id {
            return Err(Error::NotFound);
        }
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// List approved nodes for administrative setup; no connection status is implied.
    pub fn remote_desktop_nodes(&mut self, actor: &Principal) -> Result<Vec<RemoteDesktopNode>> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        actor.read(false)?;
        validate_actor(&tx, actor)?;
        if !actor.role.can_admin() || actor.scope != botbook_core::Scope::Admin {
            return Err(Error::Forbidden);
        }
        let mut statement = tx
            .prepare("SELECT id FROM remote_desktop_nodes ORDER BY approved_at DESC,id LIMIT 100")
            .map_err(storage)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(storage)?;
        let ids = rows
            .map(|row| uuid(row.map_err(storage)?))
            .collect::<Result<Vec<_>>>()?;
        drop(statement);
        let values = ids
            .into_iter()
            .map(|id| node(&tx, id))
            .collect::<Result<Vec<_>>>()?;
        tx.commit().map_err(storage)?;
        Ok(values)
    }

    pub fn remote_desktop_authorization_at(
        &mut self,
        actor: &Principal,
        id: Uuid,
        at: i64,
    ) -> Result<(bool, bool)> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        actor.read(false)?;
        let value = session(&tx, id, at)?;
        if !(actor.role.can_admin() && actor.scope == botbook_core::Scope::Admin)
            && value.requester_user_id != actor.user_id
        {
            return Err(Error::NotFound);
        }
        let caller_may_act = actor.write().is_ok();
        let view = caller_may_act && value.view_allowed && value.expires_at > at;
        let input = view
            && value
                .control_grant
                .as_ref()
                .is_some_and(|grant| grant.revoked_at.is_none() && grant.expires_at > at);
        tx.commit().map_err(storage)?;
        Ok((view, input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixture;
    use botbook_core::{Role, Scope, Secret};

    fn admin_and_requester() -> (
        tempfile::TempDir,
        crate::Store,
        Uuid,
        Principal,
        Secret,
        Principal,
        Secret,
    ) {
        let (dir, store, org, owner_token) = fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "requester",
                &Secret::new("requester test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let requester = db.authenticate(&member_token).unwrap();
        (dir, store, org, owner, owner_token, requester, member_token)
    }

    fn create_task(db: &mut crate::OrgStore, actor: &Principal) -> Uuid {
        db.enqueue(
            actor,
            "remote desktop task",
            false,
            false,
            &Uuid::new_v4().to_string(),
        )
        .unwrap()
        .id
    }

    #[test]
    fn a_label_too_long_to_enroll_is_refused_before_a_desktop_is_created() {
        let (_dir, store, org, owner, _owner_token, _requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let long = "x".repeat(129);
        assert!(matches!(
            db.record_desktop_container_action(&owner, &long, "create"),
            Err(Error::InvalidInput)
        ));
        db.record_desktop_container_action(&owner, &long[1..], "create")
            .unwrap();
    }

    #[test]
    fn default_deny_requires_approved_node_and_operator_session_approval() {
        let (_dir, store, org, owner, _owner_token, requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let task_id = create_task(&mut db, &requester);
        assert!(matches!(
            db.request_remote_desktop_session(&requester, Uuid::new_v4(), task_id, 300),
            Err(Error::NotFound)
        ));
        let node = db
            .approve_remote_desktop_node(&owner, "operator node")
            .unwrap();
        let pending = db
            .request_remote_desktop_session(&requester, node.id, task_id, 300)
            .unwrap();
        assert_eq!(pending.requester_user_id, requester.user_id);
        assert_eq!(pending.task_id, task_id);
        assert_eq!(pending.state, RemoteDesktopSessionState::Pending);
        assert!(!pending.view_allowed);
        assert!(!pending.input_allowed);
        assert!(matches!(
            db.approve_remote_desktop_session(&requester, pending.id),
            Err(Error::Forbidden)
        ));
        let approved = db
            .approve_remote_desktop_session(&owner, pending.id)
            .unwrap();
        assert_eq!(approved.state, RemoteDesktopSessionState::Approved);
        assert!(approved.view_allowed);
        assert!(!approved.input_allowed);
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn control_requires_a_separate_scoped_grant_and_revocation_is_immediate() {
        let (_dir, store, org, owner, _owner_token, requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let task_id = create_task(&mut db, &requester);
        let node = db
            .approve_remote_desktop_node(&owner, "workstation")
            .unwrap();
        let pending = db
            .request_remote_desktop_session(&requester, node.id, task_id, 600)
            .unwrap();
        let approved = db
            .approve_remote_desktop_session(&owner, pending.id)
            .unwrap();
        assert_eq!(
            db.remote_desktop_authorization_at(
                &requester,
                approved.id,
                approved.approved_at.unwrap()
            )
            .unwrap(),
            (true, false)
        );
        db.conn.execute_batch(
            "CREATE TRIGGER reject_control_grant_audit BEFORE INSERT ON audit WHEN NEW.action='remote_desktop.control_granted' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
        ).unwrap();
        assert!(matches!(
            db.grant_remote_desktop_control(&owner, approved.id, 120),
            Err(Error::Storage)
        ));
        db.conn
            .execute_batch("DROP TRIGGER reject_control_grant_audit;")
            .unwrap();
        let grant_count: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM remote_desktop_control_grants WHERE session_id=?1",
                [approved.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(grant_count, 0);
        assert_eq!(
            db.remote_desktop_authorization_at(
                &requester,
                approved.id,
                approved.approved_at.unwrap()
            )
            .unwrap(),
            (true, false)
        );
        let grant = db
            .grant_remote_desktop_control(&owner, approved.id, 120)
            .unwrap();
        assert_eq!(grant.organization_id, org);
        assert_eq!(grant.task_id, task_id);
        assert_eq!(grant.revision, 1);
        assert!(grant.expires_at <= approved.expires_at);
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, grant.granted_at)
                .unwrap(),
            (true, true)
        );
        db.conn.execute_batch(
            "CREATE TRIGGER reject_control_revoke_audit BEFORE INSERT ON audit WHEN NEW.action='remote_desktop.control_revoked' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
        ).unwrap();
        assert!(matches!(
            db.revoke_remote_desktop_control(&owner, approved.id, grant.id, grant.revision),
            Err(Error::Storage)
        ));
        db.conn
            .execute_batch("DROP TRIGGER reject_control_revoke_audit;")
            .unwrap();
        let (persisted_revision, persisted_revoked_at): (i64, Option<i64>) = db
            .conn
            .query_row(
                "SELECT revision,revoked_at FROM remote_desktop_control_grants WHERE id=?1",
                [grant.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(persisted_revision, grant.revision);
        assert_eq!(persisted_revoked_at, None);
        assert!(matches!(
            db.grant_remote_desktop_control(&owner, approved.id, 120),
            Err(Error::Conflict)
        ));
        let other_pending = db
            .request_remote_desktop_session(&requester, node.id, task_id, 600)
            .unwrap();
        let other_session = db
            .approve_remote_desktop_session(&owner, other_pending.id)
            .unwrap();
        assert!(matches!(
            db.revoke_remote_desktop_control(&owner, other_session.id, grant.id, grant.revision),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            db.revoke_remote_desktop_control(&owner, approved.id, grant.id, 9),
            Err(Error::Conflict)
        ));
        db.revoke_remote_desktop_control(&owner, approved.id, grant.id, grant.revision)
            .unwrap();
        let revoked_grant = db
            .remote_desktop_session(&requester, approved.id)
            .unwrap()
            .control_grant
            .unwrap();
        assert_eq!(revoked_grant.revision, 2);
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, grant.granted_at)
                .unwrap(),
            (true, false)
        );
        let replacement = db
            .grant_remote_desktop_control(&owner, approved.id, 120)
            .unwrap();
        assert_ne!(replacement.id, grant.id);
        assert_eq!(
            db.remote_desktop_session(&requester, approved.id)
                .unwrap()
                .control_grant
                .unwrap()
                .id,
            replacement.id
        );
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, replacement.granted_at)
                .unwrap(),
            (true, true)
        );
        assert!(matches!(
            db.revoke_remote_desktop_control(&owner, approved.id, grant.id, 2),
            Err(Error::Conflict)
        ));
        db.revoke_remote_desktop_control(&owner, approved.id, replacement.id, replacement.revision)
            .unwrap();
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, replacement.granted_at)
                .unwrap(),
            (true, false)
        );
        db.revoke_remote_desktop_session(&owner, approved.id)
            .unwrap();
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, grant.granted_at)
                .unwrap(),
            (false, false)
        );
        let actions: Vec<String> = {
            let mut statement = db
                .conn
                .prepare(
                    "SELECT action FROM audit WHERE action LIKE 'remote_desktop.%' ORDER BY seq",
                )
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            actions.iter().map(String::as_str).collect::<Vec<_>>(),
            vec![
                "remote_desktop.node_approved",
                "remote_desktop.session_requested",
                "remote_desktop.session_approved",
                "remote_desktop.control_granted",
                "remote_desktop.session_requested",
                "remote_desktop.session_approved",
                "remote_desktop.control_revoked",
                "remote_desktop.control_granted",
                "remote_desktop.control_revoked",
                "remote_desktop.session_revoked",
            ]
        );
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn all_session_operations_revalidate_requester_task_provenance() {
        let (_dir, store, org, owner, _owner_token, requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let node = db
            .approve_remote_desktop_node(&owner, "task-scoped workstation")
            .unwrap();
        let owner_task = create_task(&mut db, &owner);
        assert!(matches!(
            db.request_remote_desktop_session(&requester, node.id, owner_task, 300),
            Err(Error::NotFound)
        ));

        let requester_task = create_task(&mut db, &requester);
        let pending = db
            .request_remote_desktop_session(&requester, node.id, requester_task, 300)
            .unwrap();
        let approved = db
            .approve_remote_desktop_session(&owner, pending.id)
            .unwrap();
        let grant = db
            .grant_remote_desktop_control(&owner, approved.id, 60)
            .unwrap();
        let pending_reapproval = db
            .request_remote_desktop_session(&requester, node.id, requester_task, 300)
            .unwrap();
        assert_eq!(pending.organization_id, org);
        assert_eq!(pending.task_id, requester_task);
        assert_eq!(grant.organization_id, org);
        assert_eq!(grant.session_id, pending.id);
        assert_eq!(grant.task_id, requester_task);
        assert_eq!(grant.revision, 1);
        let now = now().unwrap();
        assert!(
            db.conn
                .execute(
                    "INSERT INTO remote_desktop_control_grants(id,session_id,task_id,granted_by,granted_at,expires_at) VALUES(?1,?2,?3,?4,?5,?6)",
                    rusqlite::params![
                        Uuid::new_v4().to_string(),
                        pending.id.to_string(),
                        owner_task.to_string(),
                        owner.user_id.to_string(),
                        now,
                        now + 30
                    ],
                )
                .is_err()
        );
        assert!(
            db.conn
                .execute(
                    "UPDATE remote_desktop_sessions SET task_id=?1 WHERE id=?2",
                    rusqlite::params![owner_task.to_string(), pending.id.to_string()],
                )
                .is_err()
        );
        db.conn
            .execute(
                "UPDATE tasks SET created_by=?1 WHERE id=?2",
                rusqlite::params![owner.user_id.to_string(), requester_task.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.remote_desktop_authorization_at(&requester, approved.id, grant.granted_at),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.remote_desktop_session(&requester, approved.id),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.grant_remote_desktop_control(&owner, approved.id, 60),
            Err(Error::Forbidden)
        ));
        // Admins must still be able to revoke an existing control grant even after task-owner drift.
        db.revoke_remote_desktop_control(&owner, approved.id, grant.id, grant.revision)
            .unwrap();
        assert!(matches!(
            db.approve_remote_desktop_session(&owner, pending_reapproval.id),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.revoke_remote_desktop_session(&owner, pending_reapproval.id),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.revoke_remote_desktop_session(&owner, approved.id),
            Err(Error::Forbidden)
        ));
    }

    #[test]
    fn expiry_and_node_revocation_fail_closed_without_claiming_transport_closure() {
        let (_dir, store, org, owner, _owner_token, requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let task_id = create_task(&mut db, &requester);
        let node = db
            .approve_remote_desktop_node(&owner, "lab machine")
            .unwrap();
        let pending = db
            .request_remote_desktop_session(&requester, node.id, task_id, 300)
            .unwrap();
        let approved = db
            .approve_remote_desktop_session(&owner, pending.id)
            .unwrap();
        let grant = db
            .grant_remote_desktop_control(&owner, approved.id, 120)
            .unwrap();
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, approved.expires_at)
                .unwrap(),
            (false, false)
        );
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, grant.expires_at)
                .unwrap(),
            (true, false)
        );
        db.revoke_remote_desktop_node(&owner, node.id).unwrap();
        assert_eq!(
            db.remote_desktop_authorization_at(&requester, approved.id, grant.granted_at)
                .unwrap(),
            (false, false)
        );
        assert_eq!(
            db.remote_desktop_session(&requester, approved.id)
                .unwrap()
                .state,
            RemoteDesktopSessionState::Revoked
        );
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn role_bounds_lifetime_and_audit_failure_roll_back_writes() {
        let (_dir, store, org, owner, _owner_token, requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let task_id = create_task(&mut db, &requester);
        let node = db
            .approve_remote_desktop_node(&owner, "workstation")
            .unwrap();
        assert!(matches!(
            db.request_remote_desktop_session(
                &requester,
                node.id,
                task_id,
                MAX_REMOTE_DESKTOP_SESSION_TTL_SECONDS + 1
            ),
            Err(Error::InvalidInput)
        ));
        let member_token = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader test password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&member_token).unwrap();
        assert!(matches!(
            db.request_remote_desktop_session(&reader, node.id, task_id, 300),
            Err(Error::Forbidden)
        ));
        db.conn.execute_batch("CREATE TRIGGER reject_remote_desktop_audit BEFORE INSERT ON audit WHEN NEW.action LIKE 'remote_desktop.%' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(matches!(
            db.request_remote_desktop_session(&requester, node.id, task_id, 300),
            Err(Error::Storage)
        ));
        let count: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM remote_desktop_sessions", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn current_session_lookup_hides_foreign_requester() {
        let (_dir, store, org, owner, _owner_token, requester, _requester_token) =
            admin_and_requester();
        let mut db = store.open(org).unwrap();
        let task_id = create_task(&mut db, &requester);
        let node = db
            .approve_remote_desktop_node(&owner, "workstation")
            .unwrap();
        let pending = db
            .request_remote_desktop_session(&requester, node.id, task_id, 300)
            .unwrap();
        let other_token = db
            .create_user(
                &owner,
                "other",
                &Secret::new("other test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let other = db.authenticate(&other_token).unwrap();
        assert!(matches!(
            db.remote_desktop_session(&other, pending.id),
            Err(Error::NotFound)
        ));
    }
}
