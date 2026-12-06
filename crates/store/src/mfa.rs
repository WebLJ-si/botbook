//! MFA transitions, password reauthentication, one-time TOTP/recovery consumption.
use super::{OrgStore, audit, identity::issue_until, now, storage};
use botbook_auth::{crypto::VaultKey, digest, new_token, totp, verify_password};
use botbook_core::{Error, Principal, Result, Secret, TokenGrant, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

#[derive(Debug)]
pub struct Enrollment {
    pub secret: Secret,
    pub uri: Secret,
    pub expires_at: i64,
}
#[derive(Debug)]
pub struct Confirmation {
    pub grant: TokenGrant,
    pub recovery_codes: Vec<Secret>,
}
fn binding(user: Uuid) -> String {
    format!("botbook/mfa/v1/{user}")
}

pub(super) fn consume(
    tx: &Transaction<'_>,
    key: &VaultKey,
    user: Uuid,
    factor: Option<&Secret>,
    time: i64,
) -> Result<bool> {
    let row: Option<(Option<Vec<u8>>, i64)> = tx
        .query_row(
            "SELECT active_secret,last_step FROM user_mfa WHERE user_id=?1",
            [user.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    // False: this account has no authenticator, so nothing was consumed.
    let Some((Some(ciphertext), last_step)) = row else {
        return Ok(false);
    };
    let factor = factor.ok_or(Error::SecondFactorRequired)?;
    if factor.expose().len() > 128 {
        return Err(Error::Unauthorized);
    }
    let secret = key.open(&ciphertext, binding(user).as_bytes())?;
    if let Ok(step) = totp::verify(&secret, factor, time) {
        if step <= last_step {
            return Err(Error::Unauthorized);
        }
        tx.execute(
            "UPDATE user_mfa SET last_step=?1 WHERE user_id=?2",
            params![step, user.to_string()],
        )
        .map_err(storage)?;
        return Ok(true);
    }
    let used = tx
        .execute(
            "DELETE FROM recovery_codes WHERE user_id=?1 AND hash=?2",
            params![user.to_string(), digest(factor.expose().as_bytes())],
        )
        .map_err(storage)?;
    if used == 1 {
        Ok(true)
    } else {
        Err(Error::Unauthorized)
    }
}
impl OrgStore {
    fn reauthenticate(&mut self, actor: &Principal, password: &Secret) -> Result<()> {
        self.reserve_login("reauth", &actor.user_id.to_string(), now()?)?;
        let hash: String = self
            .conn
            .query_row(
                "SELECT password_hash FROM users WHERE id=?1",
                [actor.user_id.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if verify_password(password, &Secret::new(hash)).is_err() {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            audit(
                &tx,
                &actor.user_id.to_string(),
                "reauth.denied",
                &actor.user_id.to_string(),
            )?;
            tx.commit().map_err(storage)?;
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
    /// Asked before a new sign-in factor is added, so that a token alone cannot add one: the
    /// password, plus an authenticator or recovery code when TOTP is on.
    pub fn reauthenticate_with_factor(
        &mut self,
        actor: &Principal,
        password: &Secret,
        factor: Option<&Secret>,
    ) -> Result<()> {
        self.reauthenticate(actor, password)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        consume(&tx, &self.key, actor.user_id, factor, now()?)?;
        tx.commit().map_err(storage)
    }
    pub fn begin_totp(&mut self, actor: &Principal, password: &Secret) -> Result<Enrollment> {
        self.reauthenticate(actor, password)?;
        let secret = totp::generate_secret()?;
        let uri = totp::provisioning_uri(&secret, &actor.user_id.to_string())?;
        let ciphertext = self.key.seal(&secret, binding(actor.user_id).as_bytes())?;
        let expires_at = now()? + 600;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let active: Option<Option<Vec<u8>>> = tx
            .query_row(
                "SELECT active_secret FROM user_mfa WHERE user_id=?1",
                [actor.user_id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if matches!(active, Some(Some(_))) {
            return Err(Error::Conflict);
        }
        tx.execute("INSERT INTO user_mfa(user_id,pending_secret,pending_expires_at) VALUES (?1,?2,?3) ON CONFLICT(user_id) DO UPDATE SET pending_secret=excluded.pending_secret,pending_expires_at=excluded.pending_expires_at",params![actor.user_id.to_string(),ciphertext,expires_at]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mfa.enrollment_started",
            &actor.user_id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(Enrollment {
            secret,
            uri,
            expires_at,
        })
    }
    pub fn confirm_totp(
        &mut self,
        actor: &Principal,
        password: &Secret,
        code: &Secret,
    ) -> Result<Confirmation> {
        self.reauthenticate(actor, password)?;
        let time = now()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let ciphertext:Vec<u8>=tx.query_row("SELECT pending_secret FROM user_mfa WHERE user_id=?1 AND pending_expires_at>?2 AND active_secret IS NULL",params![actor.user_id.to_string(),time],|r|r.get(0)).optional().map_err(storage)?.ok_or(Error::Conflict)?;
        let secret = self
            .key
            .open(&ciphertext, binding(actor.user_id).as_bytes())?;
        let step = totp::verify(&secret, code, time)?;
        tx.execute("UPDATE user_mfa SET active_secret=pending_secret,pending_secret=NULL,pending_expires_at=NULL,last_step=?1 WHERE user_id=?2",params![step,actor.user_id.to_string()]).map_err(storage)?;
        tx.execute(
            "DELETE FROM recovery_codes WHERE user_id=?1",
            [actor.user_id.to_string()],
        )
        .map_err(storage)?;
        let mut recovery_codes = Vec::new();
        for _ in 0..8 {
            let recovery = new_token();
            tx.execute(
                "INSERT INTO recovery_codes VALUES (?1,?2)",
                params![
                    actor.user_id.to_string(),
                    digest(recovery.expose().as_bytes())
                ],
            )
            .map_err(storage)?;
            recovery_codes.push(recovery);
        }
        tx.execute(
            "UPDATE tokens SET revoked=1 WHERE user_id=?1",
            [actor.user_id.to_string()],
        )
        .map_err(storage)?;
        let scope = if actor.scope.permits(actor.role.max_scope()) {
            actor.role.max_scope()
        } else {
            actor.scope
        };
        super::trusted_devices::forget(&tx, actor.user_id)?;
        let grant = issue_until(&tx, actor.user_id, scope, time + 3600)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mfa.enabled",
            &actor.user_id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(Confirmation {
            grant,
            recovery_codes,
        })
    }
    pub fn disable_totp(
        &mut self,
        actor: &Principal,
        password: &Secret,
        factor: &Secret,
    ) -> Result<()> {
        self.reauthenticate(actor, password)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let active:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM user_mfa WHERE user_id=?1 AND active_secret IS NOT NULL)",[actor.user_id.to_string()],|r|r.get(0)).map_err(storage)?;
        if !active {
            return Err(Error::Conflict);
        }
        consume(&tx, &self.key, actor.user_id, Some(factor), now()?)?;
        tx.execute(
            "DELETE FROM user_mfa WHERE user_id=?1",
            [actor.user_id.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM recovery_codes WHERE user_id=?1",
            [actor.user_id.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "UPDATE tokens SET revoked=1 WHERE user_id=?1",
            [actor.user_id.to_string()],
        )
        .map_err(storage)?;
        super::trusted_devices::forget(&tx, actor.user_id)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mfa.disabled",
            &actor.user_id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, tests::fixture};

    #[test]
    fn factor_changes_forget_trusted_devices_and_new_factors_need_reauthentication() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let password = Secret::new("password for tests".into());
        let devices = |db: &OrgStore| -> i64 {
            db.conn
                .query_row("SELECT COUNT(*) FROM trusted_devices", [], |r| r.get(0))
                .unwrap()
        };
        let key = crate::ui_documents::UiDocument::UserPasskeys(actor.user_id);
        db.trust_device(actor.user_id).unwrap();
        db.update_ui_document(&actor, key, |keys: &mut Vec<serde_json::Value>| {
            keys.push(serde_json::json!({ "id": "factor" }));
            Ok(())
        })
        .unwrap();
        assert_eq!(devices(&db), 1, "adding a passkey keeps known devices");
        db.update_ui_document(&actor, key, |keys: &mut Vec<serde_json::Value>| {
            keys.clear();
            Ok(())
        })
        .unwrap();
        assert_eq!(devices(&db), 0, "removing a passkey forgets them");

        assert!(
            db.reauthenticate_with_factor(&actor, &password, None)
                .is_ok()
        );
        let wrong = Secret::new("wrong password".into());
        assert!(db.reauthenticate_with_factor(&actor, &wrong, None).is_err());
        db.trust_device(actor.user_id).unwrap();
        let enrollment = db.begin_totp(&actor, &password).unwrap();
        let otp = code(&enrollment.secret, now().unwrap());
        let confirmed = db.confirm_totp(&actor, &password, &otp).unwrap();
        assert_eq!(devices(&db), 0, "enabling TOTP forgets them");
        let actor = db.authenticate(&confirmed.grant.token).unwrap();
        db.conn.execute("DELETE FROM login_limits", []).unwrap();
        assert!(matches!(
            db.reauthenticate_with_factor(&actor, &password, None),
            Err(Error::SecondFactorRequired)
        ));
        assert!(
            db.reauthenticate_with_factor(&actor, &password, Some(&confirmed.recovery_codes[0]))
                .is_ok()
        );
        db.trust_device(actor.user_id).unwrap();
        db.disable_totp(&actor, &password, &confirmed.recovery_codes[1])
            .unwrap();
        assert_eq!(devices(&db), 0, "disabling TOTP forgets them");
        assert!(db.verify_audit().is_ok());
    }

    fn code(secret: &Secret, time: i64) -> Secret {
        let secret = totp_rs::Secret::try_from_base32(secret.expose()).unwrap();
        let engine = totp_rs::Builder::new().with_secret(secret).build().unwrap();
        Secret::new(engine.generate(time as u64).to_string())
    }
    #[test]
    fn enrollment_revokes_old_tokens_and_requires_non_replayed_second_factor() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let password = Secret::new("password for tests".into());
        assert!(
            db.begin_totp(&actor, &Secret::new("wrong password".into()))
                .is_err()
        );
        let enrollment = db.begin_totp(&actor, &password).unwrap();
        let ciphertext: Vec<u8> = db
            .conn
            .query_row("SELECT pending_secret FROM user_mfa", [], |r| r.get(0))
            .unwrap();
        assert!(
            !ciphertext
                .windows(enrollment.secret.expose().len())
                .any(|value| value == enrollment.secret.expose().as_bytes())
        );
        let time = now().unwrap();
        let current = code(&enrollment.secret, time);
        let confirmed = db.confirm_totp(&actor, &password, &current).unwrap();
        assert_eq!(confirmed.recovery_codes.len(), 8);
        assert!(db.authenticate(&token).is_err());
        assert!(db.login_with_factor("owner", &password, None).is_err());
        assert!(
            db.login_factor_at("owner", &password, Some(&current), time)
                .is_err()
        );
        let next = code(&enrollment.secret, time + 30);
        assert!(
            db.login_factor_at("owner", &password, Some(&next), time + 30)
                .is_ok()
        );
        // Start a fresh budget window to test replay/recovery without sleeping.
        let recovery = &confirmed.recovery_codes[0];
        assert!(
            db.login_factor_at("owner", &password, Some(recovery), time + 600)
                .is_ok()
        );
        assert!(
            db.login_factor_at("owner", &password, Some(recovery), time + 601)
                .is_err()
        );
        let actor = db.authenticate(&confirmed.grant.token).unwrap();
        // Reauthentication has its own persistent budget; reset test-only counts after above failures.
        db.conn.execute("DELETE FROM login_limits", []).unwrap();
        db.disable_totp(&actor, &password, &confirmed.recovery_codes[1])
            .unwrap();
        assert!(db.authenticate(&confirmed.grant.token).is_err());
        assert!(db.login("owner", &password).is_ok());
        assert!(db.verify_audit().is_ok());
    }
    #[test]
    fn application_key_is_stable_private_and_not_regenerated_if_lost() {
        let (dir, store, _, _) = fixture();
        let reloaded = Store::new(dir.path()).unwrap();
        let sealed = store
            .key
            .seal(&Secret::new("test secret".into()), b"purpose")
            .unwrap();
        assert_eq!(
            reloaded.key.open(&sealed, b"purpose").unwrap().expose(),
            "test secret"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(dir.path().join("vault.key"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        std::fs::remove_file(dir.path().join("vault.key")).unwrap();
        assert!(Store::new(dir.path()).is_err());
    }
    #[test]
    fn simultaneous_logins_cannot_reuse_one_totp_step() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let password = Secret::new("password for tests".into());
        let enrollment = db.begin_totp(&actor, &password).unwrap();
        let time = now().unwrap();
        let confirmed = db
            .confirm_totp(&actor, &password, &code(&enrollment.secret, time))
            .unwrap();
        assert!(db.authenticate(&confirmed.grant.token).is_ok());
        let mut jobs = Vec::new();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        for _ in 0..2 {
            let store = store.clone();
            let ready = barrier.clone();
            let otp = code(&enrollment.secret, time + 30);
            jobs.push(std::thread::spawn(move || {
                let mut db = store.open(id).unwrap();
                ready.wait();
                db.login_factor_at(
                    "owner",
                    &Secret::new("password for tests".into()),
                    Some(&otp),
                    time + 30,
                )
                .is_ok()
            }));
        }
        assert_eq!(
            jobs.into_iter()
                .filter_map(|job| job.join().ok())
                .filter(|accepted| *accepted)
                .count(),
            1
        );
        assert!(db.verify_audit().is_ok());
    }
}
