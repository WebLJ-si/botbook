//! Administrative rejection terminates an unapproved task without executing it.
use super::{OrgStore, audit, event, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::TransactionBehavior;

impl OrgStore {
    pub fn reject_task(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let changed = tx
            .execute(
                "UPDATE tasks SET state='failed',error_key='approval_rejected' WHERE id=?1 AND state='awaiting_approval'",
                [id.to_string()],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(Error::Conflict);
        }
        super::bus::fail_request(&tx, id)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "task.rejected",
            &id.to_string(),
        )?;
        event(&tx, id, "failed", "approval_rejected")?;
        tx.commit().map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixture;
    use botbook_core::{EnqueueRequest, Execution, Role, Scope, Secret};
    use rusqlite::params;

    #[test]
    fn rejection_unblocks_session_and_is_audited_once() {
        let (_dir, store, org, token) = fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let reader = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader password 123".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader).unwrap();
        let session = db.create_session(&owner, None, "Review", false).unwrap();
        let request = |input, key, approval| EnqueueRequest {
            input,
            key,
            approval,
            shared: false,
            execution: &Execution::Agent,
            agent_id: None,
            session_id: Some(session.id),
            channel_id: None,
        };
        let first = db
            .enqueue_request(&owner, &request("unwanted", "first", true))
            .unwrap();
        let next = db
            .enqueue_request(&owner, &request("continue", "next", false))
            .unwrap();
        assert!(db.claim().unwrap().is_none());
        let audit_before = db.verify_audit().unwrap();
        assert!(matches!(
            db.reject_task(&reader, first.id),
            Err(Error::Forbidden)
        ));
        assert_eq!(
            db.task(&owner, first.id).unwrap().state,
            "awaiting_approval"
        );
        assert_eq!(db.verify_audit().unwrap(), audit_before);
        db.reject_task(&owner, first.id).unwrap();
        let rejected = db.task(&owner, first.id).unwrap();
        assert_eq!(rejected.state, "failed");
        assert_eq!(rejected.error.as_deref(), Some("approval_rejected"));
        assert!(rejected.output.is_none());
        let events = db.events(&owner, first.id, 0).unwrap();
        assert_eq!(events.last().unwrap().kind, "failed");
        assert_eq!(events.last().unwrap().data, "approval_rejected");
        assert_eq!(db.verify_audit().unwrap(), audit_before + 1);
        assert!(matches!(
            db.reject_task(&owner, first.id),
            Err(Error::Conflict)
        ));
        assert_eq!(db.verify_audit().unwrap(), audit_before + 1);
        assert_eq!(db.events(&owner, first.id, 0).unwrap().len(), events.len());
        let action: String = db
            .conn
            .query_row(
                "SELECT action FROM audit ORDER BY seq DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(action, "task.rejected");
        assert_eq!(db.claim().unwrap().unwrap().id, next.id);
        // Rejection adds no fabricated assistant answer to conversation history.
        assert_eq!(db.messages(&owner, session.id, None).unwrap().len(), 2);
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn only_current_admin_can_reject_and_only_before_approval() {
        let (_dir, store, org, token) = fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let queued = db.enqueue(&owner, "queued", false, false, "q").unwrap();
        assert!(matches!(
            db.reject_task(&owner, queued.id),
            Err(Error::Conflict)
        ));
        assert_eq!(db.claim().unwrap().unwrap().id, queued.id);
        assert!(matches!(
            db.reject_task(&owner, queued.id),
            Err(Error::Conflict)
        ));
        db.complete(queued.id, "done").unwrap();
        assert!(matches!(
            db.reject_task(&owner, queued.id),
            Err(Error::Conflict)
        ));
        assert_eq!(
            db.task(&owner, queued.id).unwrap().output.as_deref(),
            Some("done")
        );
        let pending = db.enqueue(&owner, "pending", false, true, "p").unwrap();
        db.revoke_token(&owner, owner.token_id).unwrap();
        assert!(matches!(
            db.reject_task(&owner, pending.id),
            Err(Error::Unauthorized)
        ));
        let state: String = db
            .conn
            .query_row(
                "SELECT state FROM tasks WHERE id=?1",
                [pending.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(state, "awaiting_approval");
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn event_failure_rolls_back_rejection_and_audit() {
        let (_dir, store, org, token) = fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let pending = db.enqueue(&owner, "pending", false, true, "p").unwrap();
        let audit_before = db.verify_audit().unwrap();
        db.conn.execute_batch("CREATE TEMP TRIGGER fail_rejection_event BEFORE INSERT ON events WHEN NEW.kind='failed' BEGIN SELECT RAISE(ABORT, 'test event failure'); END;").unwrap();
        assert!(matches!(
            db.reject_task(&owner, pending.id),
            Err(Error::Storage)
        ));
        assert_eq!(
            db.task(&owner, pending.id).unwrap().state,
            "awaiting_approval"
        );
        assert_eq!(db.task(&owner, pending.id).unwrap().error, None);
        assert_eq!(db.verify_audit().unwrap(), audit_before);
        let events: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE task_id=?1 AND kind='failed'",
                params![pending.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(events, 0);
    }
}
