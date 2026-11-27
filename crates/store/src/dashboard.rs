//! Metadata-only dashboard invalidation cursors.
use super::{OrgStore, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Role};

impl OrgStore {
    /// Returns the private database watermark and whether a visible task event followed `after`.
    /// The watermark is for server-side polling only and must never be sent to clients.
    pub fn dashboard_refresh_since(&self, actor: &Principal, after: i64) -> Result<(i64, bool)> {
        actor.read(true)?;
        if after < 0 {
            return Err(Error::InvalidInput);
        }
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let latest: i64 = tx
            .query_row("SELECT COALESCE(MAX(id),0) FROM events", [], |row| {
                row.get(0)
            })
            .map_err(storage)?;
        let guest = actor.role == Role::Guest;
        let visible: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM events e JOIN tasks t ON t.id=e.task_id WHERE e.id>?1 AND ((?2=1 AND t.shared=1 AND NOT EXISTS(SELECT 1 FROM collaboration_dispatch d WHERE d.task_id=t.id)) OR (?2=0 AND (NOT EXISTS(SELECT 1 FROM collaboration_dispatch d WHERE d.task_id=t.id) OR EXISTS(SELECT 1 FROM collaboration_dispatch d JOIN collaboration_rooms r ON r.id=d.room_id WHERE d.task_id=t.id AND (r.kind='organization' OR ?3=1 OR EXISTS(SELECT 1 FROM collaboration_room_members m JOIN agents a ON a.id=m.agent_id JOIN profiles p ON p.id=a.profile_id WHERE m.room_id=r.id AND p.owner_user_id=?4)))))))",
                rusqlite::params![after, guest, actor.role.can_admin(), actor.user_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        Ok((latest, visible))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope, Secret};

    #[test]
    fn dashboard_watermark_is_metadata_only_and_filters_shared_task_visibility() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let guest_token = db
            .create_user(
                &owner,
                "dashboard-guest",
                &Secret::new("fixture guest password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let guest = db.authenticate(&guest_token).unwrap();
        let shared = db
            .enqueue(
                &owner,
                "private dashboard payload",
                true,
                false,
                "dashboard-shared",
            )
            .unwrap();
        let private = db
            .enqueue(
                &owner,
                "secret dashboard payload",
                false,
                true,
                "dashboard-private",
            )
            .unwrap();
        let (watermark, owner_changed) = db.dashboard_refresh_since(&owner, 0).unwrap();
        let (guest_watermark, guest_changed) = db.dashboard_refresh_since(&guest, 0).unwrap();
        assert!(owner_changed);
        assert!(guest_changed);
        assert_eq!(guest_watermark, watermark);
        let shared_event: i64 = db
            .conn
            .query_row(
                "SELECT id FROM events WHERE task_id=?1 ORDER BY id DESC LIMIT 1",
                [shared.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let (_, guest_after_private) = db.dashboard_refresh_since(&guest, shared_event).unwrap();
        assert!(!guest_after_private);
        let (_, owner_after_private) = db.dashboard_refresh_since(&owner, shared_event).unwrap();
        assert!(owner_after_private);
        assert!(watermark > 0 && shared.id != private.id);
        assert!(matches!(
            db.dashboard_refresh_since(&owner, -1),
            Err(Error::InvalidInput)
        ));
        let serialized = format!("{watermark} {owner_changed} {guest_changed}");
        assert!(!serialized.contains("dashboard payload"));
        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [&owner.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.dashboard_refresh_since(&owner, 0),
            Err(Error::Unauthorized)
        ));
        let (other_org, other_token) = store
            .bootstrap(
                "Other dashboard org",
                "other-owner",
                &Secret::new("fixture other password".into()),
            )
            .unwrap();
        let other_db = store.open(other_org).unwrap();
        let outsider = other_db.authenticate(&other_token).unwrap();
        assert!(matches!(
            db.dashboard_refresh_since(&outsider, 0),
            Err(Error::Unauthorized)
        ));
    }
}
