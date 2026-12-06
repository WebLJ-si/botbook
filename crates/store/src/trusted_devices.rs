//! A browser that signed in with password and passkey together may later use the passkey alone.
use super::{
    OrgStore, audit,
    identity::{SESSION_SECONDS, issue_until},
    now, storage, uuid,
};
use botbook_auth::{digest, new_token};
use botbook_core::{Error, Result, Role, Secret, TokenGrant, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

/// Oldest devices are forgotten first, so a stolen password cannot pile up trusted devices.
const MAX_DEVICES_PER_USER: i64 = 20;

/// A change of sign-in factors ends passkey-only sign-in; the next one needs the password again.
pub(super) fn forget(tx: &Transaction<'_>, user: Uuid) -> Result<()> {
    tx.execute(
        "DELETE FROM trusted_devices WHERE user_id=?1",
        [user.to_string()],
    )
    .map_err(storage)?;
    Ok(())
}

impl OrgStore {
    /// Call after a successful password and passkey sign-in. The secret is shown once and only its digest is kept.
    pub fn trust_device(&mut self, user: Uuid) -> Result<Secret> {
        let time = now()?;
        let secret = new_token();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        tx.execute(
            "INSERT INTO trusted_devices(hash,user_id,created_at,last_used_at) VALUES(?1,?2,?3,?3)",
            params![digest(secret.expose().as_bytes()), user.to_string(), time],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM trusted_devices WHERE user_id=?1 AND hash NOT IN (SELECT hash FROM trusted_devices WHERE user_id=?1 ORDER BY last_used_at DESC LIMIT ?2)",
            params![user.to_string(), MAX_DEVICES_PER_USER],
        )
        .map_err(storage)?;
        audit(&tx, &user.to_string(), "device.trusted", &user.to_string())?;
        tx.commit().map_err(storage)?;
        Ok(secret)
    }

    /// Signs in with a verified passkey assertion and a device secret from an earlier full sign-in.
    pub fn login_with_trusted_passkey(
        &mut self,
        username: &str,
        device: &Secret,
        credential_id: &str,
        origin: &str,
        public_key_b64: &str,
    ) -> Result<TokenGrant> {
        let time = now()?;
        if username.is_empty() || username.len() > 200 || device.expose().len() > 200 {
            return Err(Error::Unauthorized);
        }
        self.reserve_login("login", username, time)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let account: Option<(String, String)> = tx
            .query_row("SELECT id,role FROM users WHERE name=?1", [username], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(storage)?;
        let Some((user, role)) = account else {
            return Err(Error::Unauthorized);
        };
        let user = uuid(user)?;
        let role: Role = role.parse()?;
        let known = tx
            .execute(
                "UPDATE trusted_devices SET last_used_at=?3 WHERE hash=?1 AND user_id=?2",
                params![digest(device.expose().as_bytes()), user.to_string(), time],
            )
            .map_err(storage)?;
        // The passkey must still be registered; removing it ends passkey-only sign-in at once.
        let current: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM ui_documents d,json_each(d.document) k WHERE d.key=?1 AND json_extract(k.value,'$.user_id')=?2 AND json_extract(k.value,'$.id')=?3 AND json_extract(k.value,'$.origin')=?4 AND json_extract(k.value,'$.public_key_b64')=?5)",
            params![format!("user_passkeys:{user}"), user.to_string(), credential_id, origin, public_key_b64],
            |row| row.get(0),
        ).map_err(storage)?;
        if known == 0 || !current {
            audit(&tx, &user.to_string(), "login.denied", &user.to_string())?;
            tx.commit().map_err(storage)?;
            return Err(Error::Unauthorized);
        }
        let grant = issue_until(&tx, user, role.max_scope(), time + SESSION_SECONDS)?;
        audit(
            &tx,
            &user.to_string(),
            "login.passkey_device",
            &grant.info.id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(grant)
    }
}

#[cfg(test)]
mod tests {
    use botbook_core::Secret;

    #[test]
    fn unknown_or_other_users_devices_cannot_sign_in() {
        let (_dir, store, org, _token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db
            .user_id_for_username("owner")
            .unwrap()
            .expect("fixture owner");
        let device = db.trust_device(owner).unwrap();
        // No passkey is registered, so even a known device is refused.
        assert!(
            db.login_with_trusted_passkey("owner", &device, "id", "https://x", "key")
                .is_err()
        );
        assert!(
            db.login_with_trusted_passkey(
                "owner",
                &Secret::new("nope".into()),
                "id",
                "https://x",
                "key"
            )
            .is_err()
        );
        let kept: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM trusted_devices", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 1);
    }
}
