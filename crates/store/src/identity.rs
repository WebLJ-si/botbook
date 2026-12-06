//! Identity operations. Rate budgets are persistent, and token writes are audited atomically.
use super::{OrgStore, audit, now, storage, uuid};
use botbook_auth::{digest, new_token, verify_password};
use botbook_core::{Error, Principal, Result, Role, Scope, Secret, TokenGrant, TokenInfo, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

/// Sign-ins last a month, so the owner is not asked again every hour.
pub(super) const SESSION_SECONDS: i64 = 30 * 86400;

pub(super) fn issue_until(
    tx: &Transaction<'_>,
    user: Uuid,
    scope: Scope,
    expires_at: i64,
) -> Result<TokenGrant> {
    let token = new_token();
    let info = TokenInfo {
        id: Uuid::new_v4(),
        user_id: user,
        scope,
        expires_at,
        revoked: false,
    };
    tx.execute(
        "INSERT INTO tokens(id,hash,user_id,scope,expires_at) VALUES (?1,?2,?3,?4,?5)",
        params![
            info.id.to_string(),
            digest(token.expose().as_bytes()),
            user.to_string(),
            scope.key(),
            expires_at
        ],
    )
    .map_err(storage)?;
    Ok(TokenGrant { token, info })
}
impl OrgStore {
    /// Both successful and failed logins spend a slot; this bounds Argon2 work and token minting.
    pub fn login(&mut self, username: &str, password: &Secret) -> Result<TokenGrant> {
        self.login_with_factor(username, password, None)
    }
    pub fn login_with_factor(
        &mut self,
        username: &str,
        password: &Secret,
        factor: Option<&Secret>,
    ) -> Result<TokenGrant> {
        self.login_factor_at(username, password, factor, now()?)
    }
    #[cfg(test)]
    fn login_at(&mut self, username: &str, password: &Secret, time: i64) -> Result<TokenGrant> {
        self.login_factor_at(username, password, None, time)
    }
    pub(super) fn login_factor_at(
        &mut self,
        username: &str,
        password: &Secret,
        factor: Option<&Secret>,
        time: i64,
    ) -> Result<TokenGrant> {
        if username.is_empty() || username.len() > 200 || password.expose().len() > 1024 {
            return Err(Error::Unauthorized);
        }
        self.reserve_login("login", username, time)?;
        let account: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT id,password_hash,role FROM users WHERE name=?1",
                [username],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        // Verify an actual Argon2 hash even for an unknown account. Do not expose existence in errors.
        let fallback: String = self
            .conn
            .query_row(
                "SELECT password_hash FROM users WHERE role='owner' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .map_err(storage)?;
        let hash = Secret::new(account.as_ref().map(|a| a.1.clone()).unwrap_or(fallback));
        let valid = verify_password(password, &hash).is_ok() && account.is_some();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if !valid {
            audit(
                &tx,
                "anonymous",
                "login.denied",
                &digest(username.as_bytes()),
            )?;
            tx.commit().map_err(storage)?;
            return Err(Error::Unauthorized);
        }
        let (user, _, role) = account.ok_or(Error::Unauthorized)?;
        let role: Role = role.parse()?;
        let user = uuid(user)?;
        // A registered passkey is a second factor too: without an authenticator the password
        // alone must not sign in. The passkey sign-in route covers that case.
        let second = super::mfa::consume(&tx, &self.key, user, factor, time).and_then(|used| {
            if !used && super::ui_documents::has_passkey(&tx, &self.folder, user)? {
                return Err(Error::SecondFactorRequired);
            }
            Ok(())
        });
        if let Err(error) = second {
            audit(&tx, &user.to_string(), "login.denied", &user.to_string())?;
            tx.commit().map_err(storage)?;
            return Err(error);
        }
        let grant = issue_until(&tx, user, role.max_scope(), time + SESSION_SECONDS)?;
        audit(
            &tx,
            &user.to_string(),
            "login.succeeded",
            &grant.info.id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(grant)
    }
    pub fn user_id_for_username(&self, username: &str) -> Result<Option<Uuid>> {
        if username.is_empty() || username.len() > 200 {
            return Ok(None);
        }
        let found: Option<String> = self
            .conn
            .query_row("SELECT id FROM users WHERE name=?1", [username], |r| {
                r.get(0)
            })
            .optional()
            .map_err(storage)?;
        found.map(uuid).transpose()
    }
    /// Completes a 2FA login after the caller has cryptographically verified a WebAuthn Passkey
    /// assertion for `username`. Still verifies the Argon2 password and enforces login rate limits.
    pub fn login_with_verified_passkey(
        &mut self,
        username: &str,
        password: &Secret,
        credential_id: &str,
        origin: &str,
        public_key_b64: &str,
    ) -> Result<TokenGrant> {
        let time = now()?;
        if username.is_empty() || username.len() > 200 || password.expose().len() > 1024 {
            return Err(Error::Unauthorized);
        }
        self.reserve_login("login", username, time)?;
        let account: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT id,password_hash,role FROM users WHERE name=?1",
                [username],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let fallback: String = self
            .conn
            .query_row(
                "SELECT password_hash FROM users WHERE role='owner' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .map_err(storage)?;
        let hash = Secret::new(account.as_ref().map(|a| a.1.clone()).unwrap_or(fallback));
        let valid = verify_password(password, &hash).is_ok() && account.is_some();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if !valid {
            audit(
                &tx,
                "anonymous",
                "login.denied",
                &digest(username.as_bytes()),
            )?;
            tx.commit().map_err(storage)?;
            return Err(Error::Unauthorized);
        }
        let (user, _, role) = account.ok_or(Error::Unauthorized)?;
        let role: Role = role.parse()?;
        let user = uuid(user)?;
        // Recheck after password verification, under the same write lock as token issuance.
        // Removing the factor while Argon2 runs must revoke this login attempt as well.
        let current: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM ui_documents d,json_each(d.document) k WHERE d.key=?1 AND json_extract(k.value,'$.user_id')=?2 AND json_extract(k.value,'$.id')=?3 AND json_extract(k.value,'$.origin')=?4 AND json_extract(k.value,'$.public_key_b64')=?5)",
            params![format!("user_passkeys:{user}"), user.to_string(), credential_id, origin, public_key_b64],
            |row| row.get(0),
        ).map_err(storage)?;
        if !current {
            return Err(Error::Unauthorized);
        }
        let grant = issue_until(&tx, user, role.max_scope(), time + SESSION_SECONDS)?;
        audit(
            &tx,
            &user.to_string(),
            "login.passkey_2fa",
            &grant.info.id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(grant)
    }
    /// `scope` keeps the password sign-in and the authenticated re-auth counters apart.
    /// Re-auth callers are already signed in, so they do not draw on the anonymous global bucket.
    pub(super) fn reserve_login(&mut self, scope: &str, username: &str, time: i64) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        // Bounded retention: one account row per attempted username, removed after ten minutes.
        tx.execute("DELETE FROM login_limits WHERE bucket < ?1", [time - 600])
            .map_err(storage)?;
        let user_key = format!("user:{scope}:{}", digest(username.as_bytes()));
        let mut buckets = vec![(user_key, 300, 5)];
        if scope == "login" {
            buckets.push(("global".to_owned(), 60, 30));
        }
        // Check every bucket before counting any, so a rejected request spends nothing elsewhere.
        let mut counted = Vec::new();
        for (key, window, limit) in buckets {
            let bucket = time - time % window;
            let attempts: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT bucket,attempts FROM login_limits WHERE key=?1",
                    [&key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(storage)?;
            if let Some((old, n)) = attempts {
                if old == bucket && n >= limit {
                    // Audit only the first rejection of a window; later ones add nothing.
                    if n == limit {
                        audit(
                            &tx,
                            "anonymous",
                            "login.rate_limited",
                            &digest(username.as_bytes()),
                        )?;
                        tx.execute(
                            "UPDATE login_limits SET attempts=attempts+1 WHERE key=?1",
                            [&key],
                        )
                        .map_err(storage)?;
                    }
                    tx.commit().map_err(storage)?;
                    return Err(Error::RateLimited);
                }
            }
            counted.push((key, bucket));
        }
        for (key, bucket) in counted {
            tx.execute("INSERT INTO login_limits(key,bucket,attempts) VALUES (?1,?2,1) ON CONFLICT(key) DO UPDATE SET bucket=excluded.bucket, attempts=CASE WHEN login_limits.bucket=excluded.bucket THEN login_limits.attempts+1 ELSE 1 END",params![key,bucket]).map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }
    pub fn tokens(&self, actor: &Principal) -> Result<Vec<TokenInfo>> {
        let mut stmt=self.conn.prepare("SELECT id,scope,expires_at,revoked FROM tokens WHERE user_id=?1 ORDER BY expires_at DESC,id LIMIT 100").map_err(storage)?;
        let rows = stmt
            .query_map([actor.user_id.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|row| {
            let (id, scope, expires_at, revoked) = row.map_err(storage)?;
            let scope = match scope.as_str() {
                "read" => Scope::Read,
                "write" => Scope::Write,
                "admin" => Scope::Admin,
                _ => return Err(Error::Storage),
            };
            Ok(TokenInfo {
                id: uuid(id)?,
                user_id: actor.user_id,
                scope,
                expires_at,
                revoked,
            })
        })
        .collect()
    }
    pub fn create_token(
        &mut self,
        actor: &Principal,
        scope: Scope,
        lifetime_seconds: i64,
    ) -> Result<TokenGrant> {
        if !actor.scope.permits(scope) || !actor.role.max_scope().permits(scope) {
            return Err(Error::Forbidden);
        }
        if !(60..=86400 * 30).contains(&lifetime_seconds) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let time = now()?;
        let parent_expiry:i64=tx.query_row("SELECT expires_at FROM tokens WHERE id=?1 AND user_id=?2 AND revoked=0 AND expires_at>?3",params![actor.token_id.to_string(),actor.user_id.to_string(),time],|r|r.get(0)).optional().map_err(storage)?.ok_or(Error::Unauthorized)?;
        let grant = issue_until(
            &tx,
            actor.user_id,
            scope,
            parent_expiry.min(time + lifetime_seconds),
        )?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "token.created",
            &grant.info.id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(grant)
    }
    pub fn revoke_token(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let user: String = tx
            .query_row(
                "SELECT user_id FROM tokens WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if user != actor.user_id.to_string() {
            actor.admin()?;
        }
        tx.execute("UPDATE tokens SET revoked=1 WHERE id=?1", [id.to_string()])
            .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "token.revoked",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    /// Rotation preserves expiry and scope; it cannot extend the lifetime of a stolen token.
    pub fn rotate_token(&mut self, actor: &Principal) -> Result<TokenGrant> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let expiry:i64=tx.query_row("SELECT expires_at FROM tokens WHERE id=?1 AND user_id=?2 AND revoked=0 AND expires_at>?3",params![actor.token_id.to_string(),actor.user_id.to_string(),now()?],|r|r.get(0)).optional().map_err(storage)?.ok_or(Error::Unauthorized)?;
        tx.execute(
            "UPDATE tokens SET revoked=1 WHERE id=?1",
            [actor.token_id.to_string()],
        )
        .map_err(storage)?;
        let grant = issue_until(&tx, actor.user_id, actor.scope, expiry)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "token.rotated",
            &grant.info.id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(grant)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn password_alone_is_refused_once_a_passkey_is_registered() {
        use botbook_core::{Error, Secret};
        let (_dir, store, org, owner_token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let password = Secret::new("password for tests".into());
        assert!(db.login("owner", &password).is_ok());
        let key = crate::ui_documents::UiDocument::UserPasskeys(owner.user_id);
        db.update_ui_document(&owner, key, |keys: &mut Vec<serde_json::Value>| {
            keys.push(serde_json::json!({ "id": "factor" }));
            Ok(())
        })
        .unwrap();
        assert!(matches!(
            db.login("owner", &password),
            Err(Error::SecondFactorRequired)
        ));
        // An account without an authenticator cannot be satisfied by any typed code.
        assert!(matches!(
            db.login_with_factor("owner", &password, Some(&Secret::new("123456".into()))),
            Err(Error::SecondFactorRequired)
        ));
        // A wrong password learns nothing about the account's factors.
        assert!(matches!(
            db.login("owner", &Secret::new("not the password".into())),
            Err(Error::Unauthorized)
        ));
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn passkey_login_rechecks_current_factor_before_issuing_a_token() {
        let (_dir, store, org, owner_token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let key = crate::ui_documents::UiDocument::UserPasskeys(owner.user_id);
        db.update_ui_document(&owner, key, |keys: &mut Vec<serde_json::Value>| {
            keys.push(serde_json::json!({ "id": "factor", "user_id": owner.user_id, "origin": "https://botbook.local", "public_key_b64": "verified-key" }));
            Ok(())
        }).unwrap();
        let password = botbook_core::Secret::new("password for tests".into());
        assert!(
            db.login_with_verified_passkey(
                "owner",
                &password,
                "factor",
                "https://botbook.local",
                "verified-key"
            )
            .is_ok()
        );
        // The signature verifier's snapshot can outlive a concurrent factor removal.
        db.update_ui_document(&owner, key, |keys: &mut Vec<serde_json::Value>| {
            keys.clear();
            Ok(())
        })
        .unwrap();
        let before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM tokens", [], |row| row.get(0))
            .unwrap();
        assert!(matches!(
            db.login_with_verified_passkey(
                "owner",
                &password,
                "factor",
                "https://botbook.local",
                "verified-key"
            ),
            Err(botbook_core::Error::Unauthorized)
        ));
        assert_eq!(
            db.conn
                .query_row("SELECT COUNT(*) FROM tokens", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            before
        );
    }
    use super::*;
    use crate::tests::fixture;
    #[test]
    fn rejected_login_attempts_do_not_spend_the_global_bucket_or_flood_the_audit() {
        let (_dir, store, id, _token) = fixture();
        let mut db = store.open(id).unwrap();
        for _ in 0..5 {
            db.reserve_login("login", "same", 1000).unwrap();
        }
        for _ in 0..20 {
            assert!(db.reserve_login("login", "same", 1000).is_err());
        }
        let global: i64 = db
            .conn
            .query_row(
                "SELECT attempts FROM login_limits WHERE key='global'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(global, 5);
        let audits: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM audit WHERE action='login.rate_limited'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(audits, 1);
        // The same text under the re-auth scope is a separate counter.
        db.reserve_login("reauth", "same", 1000).unwrap();
    }
    #[test]
    fn password_login_throttle_persists_and_scopes_cannot_escalate() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let admin = db.authenticate(&token).unwrap();
        let grant = db
            .login("owner", &Secret::new("password for tests".into()))
            .unwrap();
        assert_eq!(grant.info.scope, Scope::Admin);
        let read = db.create_token(&admin, Scope::Read, 600).unwrap();
        let reader = db.authenticate(&read.token).unwrap();
        assert!(db.create_token(&reader, Scope::Write, 600).is_err());
        assert!(db.create_token(&admin, Scope::Read, 86400 * 31).is_err());
        let rotated = db.rotate_token(&reader).unwrap();
        assert_eq!(rotated.info.expires_at, read.info.expires_at);
        assert!(db.authenticate(&read.token).is_err());
        let current = db.authenticate(&rotated.token).unwrap();
        db.revoke_token(&current, rotated.info.id).unwrap();
        assert!(db.authenticate(&rotated.token).is_err());
        assert!(db.tokens(&admin).unwrap().iter().any(|token| token.revoked));
        for _ in 0..5 {
            assert!(matches!(
                db.login_at("unknown", &Secret::new("incorrect".into()), 900),
                Err(Error::Unauthorized)
            ));
        }
        drop(db);
        let mut db = store.open(id).unwrap();
        assert!(matches!(
            db.login_at("unknown", &Secret::new("incorrect".into()), 901),
            Err(Error::RateLimited)
        ));
        assert!(matches!(
            db.login_at("unknown", &Secret::new("incorrect".into()), 1200),
            Err(Error::Unauthorized)
        ));
        assert!(db.verify_audit().is_ok());
    }
    #[test]
    fn non_admin_cannot_revoke_another_users_token() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let admin = db.authenticate(&token).unwrap();
        let member = db
            .create_user(
                &admin,
                "member",
                &Secret::new("member password test".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = db.authenticate(&member).unwrap();
        assert!(db.revoke_token(&member, admin.token_id).is_err());
        assert!(db.authenticate(&token).is_ok());
    }
    #[test]
    fn version_one_upgrade_preserves_existing_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::Store::new(dir.path()).unwrap();
        let id = Uuid::new_v4();
        let user = Uuid::new_v4();
        let folder = dir.path().join("organizations").join(id.to_string());
        std::fs::create_dir(&folder).unwrap();
        let conn = rusqlite::Connection::open(folder.join("store.sqlite")).unwrap();
        conn.execute_batch(include_str!("../migrations/001.sql"))
            .unwrap();
        let password = Secret::new("old version password".into());
        let hash = botbook_auth::hash_password(&password).unwrap();
        conn.execute(
            "INSERT INTO users VALUES (?1,'owner',?2,'owner')",
            params![user.to_string(), hash.expose()],
        )
        .unwrap();
        let token = new_token();
        conn.execute(
            "INSERT INTO tokens(hash,user_id,scope,expires_at) VALUES (?1,?2,'admin',?3)",
            params![
                digest(token.expose().as_bytes()),
                user.to_string(),
                now().unwrap() + 3600
            ],
        )
        .unwrap();
        drop(conn);
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        assert_eq!(actor.user_id, user);
        assert!(!actor.token_id.is_nil());
        assert!(db.login("owner", &password).is_ok());
        let version: i64 = db
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, crate::SCHEMA_VERSION);
    }
}
