//! Default-off channel configuration; credential output is restricted to the trusted worker.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_auth::digest;
use botbook_core::{
    Error, Principal, Result, Role, Scope, Secret, TelegramConfig, TelegramRuntime, TelegramSetup,
    Uuid,
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use std::collections::BTreeSet;

fn binding(id: Uuid) -> String {
    format!("botbook/telegram/token/v1/{id}")
}
fn validate_bot_token(token: &Secret) -> Result<()> {
    let Some((id, key)) = token.expose().split_once(':') else {
        return Err(Error::InvalidInput);
    };
    if id.is_empty()
        || id.len() > 20
        || !id.bytes().all(|c| c.is_ascii_digit())
        || key.len() < 20
        || key.len() > 128
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}
impl OrgStore {
    pub fn create_telegram(
        &mut self,
        actor: &Principal,
        setup: &TelegramSetup<'_>,
    ) -> Result<TelegramConfig> {
        actor.admin()?;
        validate_bot_token(setup.bot_token)?;
        if setup.name.trim().is_empty()
            || setup.name.len() > 200
            || setup.name.chars().any(char::is_control)
            || setup.chat_id == 0
            || setup.allowed_users.is_empty()
            || setup.allowed_users.len() > 1000
            || setup.allowed_users.contains(&0)
        {
            return Err(Error::InvalidInput);
        }
        let service = self.authenticate(setup.service_token)?;
        if service.role != Role::Member || service.scope != Scope::Write {
            return Err(Error::Forbidden);
        }
        // The channel's service user gains access to this conversation through the binding.
        self.session(actor, setup.session_id)?;
        let users = setup
            .allowed_users
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let id = Uuid::new_v4();
        let token = self.key.seal(setup.bot_token, binding(id).as_bytes())?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let count: i64 = tx
            .query_row("SELECT count(*) FROM telegram_channels", [], |r| r.get(0))
            .map_err(storage)?;
        if count >= 8 {
            return Err(Error::Conflict);
        }
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM telegram_channels WHERE name=?1 OR bot_token_hash=?2)",
                params![setup.name, digest(setup.bot_token.expose().as_bytes())],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if exists {
            return Err(Error::Conflict);
        }
        tx.execute("INSERT INTO telegram_channels(id,name,session_id,chat_id,allowed_users,service_user_id,service_token_id,bot_token,require_approval,bot_token_hash) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![id.to_string(),setup.name,setup.session_id.to_string(),setup.chat_id,serde_json::to_string(&users).map_err(storage)?,service.user_id.to_string(),service.token_id.to_string(),token,setup.require_approval,digest(setup.bot_token.expose().as_bytes())]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "telegram.configured",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        self.telegram(actor, id)
    }
    pub fn telegram(&self, actor: &Principal, id: Uuid) -> Result<TelegramConfig> {
        actor.admin()?;
        self.read_telegram(id)
    }
    pub fn telegram_channels(&self, actor: &Principal) -> Result<Vec<TelegramConfig>> {
        actor.admin()?;
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM telegram_channels ORDER BY id")
            .map_err(storage)?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?;
        ids.map(|id| self.read_telegram(uuid(id.map_err(storage)?)?))
            .collect()
    }
    pub(super) fn read_telegram(&self, id: Uuid) -> Result<TelegramConfig> {
        let raw=self.conn.query_row("SELECT name,enabled,session_id,chat_id,allowed_users,service_user_id,require_approval,next_offset,last_error FROM telegram_channels WHERE id=?1",[id.to_string()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,bool>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,bool>(6)?,r.get::<_,i64>(7)?,r.get::<_,Option<String>>(8)?))).optional().map_err(storage)?.ok_or(Error::NotFound)?;
        Ok(TelegramConfig {
            id,
            name: raw.0,
            enabled: raw.1,
            session_id: uuid(raw.2)?,
            chat_id: raw.3,
            allowed_users: serde_json::from_str(&raw.4).map_err(storage)?,
            service_user_id: uuid(raw.5)?,
            require_approval: raw.6,
            next_offset: raw.7,
            last_error: raw.8,
        })
    }
    /// Internal identity lookup is never an HTTP authentication method; only configured channel IDs use it.
    pub(super) fn telegram_actor(&self, id: Uuid) -> Result<(TelegramConfig, Principal)> {
        let config = self.read_telegram(id)?;
        if !config.enabled {
            return Err(Error::ChannelUnavailable);
        }
        let record=self.conn.query_row("SELECT t.id,u.id,u.role,t.scope FROM telegram_channels c JOIN tokens t ON t.id=c.service_token_id JOIN users u ON u.id=t.user_id WHERE c.id=?1 AND t.revoked=0 AND t.expires_at>?2",params![id.to_string(),now()?],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional().map_err(storage)?.ok_or(Error::Unauthorized)?;
        if record.2 != "member"
            || record.3 != "write"
            || record.1 != config.service_user_id.to_string()
        {
            return Err(Error::Forbidden);
        }
        let actor = Principal {
            token_id: uuid(record.0)?,
            user_id: uuid(record.1)?,
            role: Role::Member,
            scope: Scope::Write,
        };
        self.session(&actor, config.session_id)?;
        Ok((config, actor))
    }
    pub fn enabled_telegram_channels(&self) -> Result<Vec<Uuid>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM telegram_channels WHERE enabled=1 ORDER BY id")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?;
        rows.map(|id| uuid(id.map_err(storage)?)).collect()
    }
    pub fn telegram_runtime(&self, id: Uuid) -> Result<TelegramRuntime> {
        let (config, _) = self.telegram_actor(id)?;
        let ciphertext: Vec<u8> = self
            .conn
            .query_row(
                "SELECT bot_token FROM telegram_channels WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        Ok(TelegramRuntime {
            config,
            bot_token: self.key.open(&ciphertext, binding(id).as_bytes())?,
        })
    }
    pub fn set_telegram_enabled(
        &mut self,
        actor: &Principal,
        id: Uuid,
        enabled: bool,
    ) -> Result<()> {
        actor.admin()?;
        let config = self.read_telegram(id)?;
        if enabled {
            // Validate the same immutable service-user identity, even after credential rotation/expiry.
            let service=self.conn.query_row("SELECT u.role,t.scope FROM telegram_channels c JOIN tokens t ON t.id=c.service_token_id JOIN users u ON u.id=t.user_id WHERE c.id=?1 AND u.id=?2 AND t.revoked=0 AND t.expires_at>?3",params![id.to_string(),config.service_user_id.to_string(),now()?],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional().map_err(storage)?.ok_or(Error::Unauthorized)?;
            if service.0 != "member" || service.1 != "write" {
                return Err(Error::Forbidden);
            }
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        tx.execute(
            "UPDATE telegram_channels SET enabled=?1 WHERE id=?2",
            params![enabled, id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            if enabled {
                "telegram.enabled"
            } else {
                "telegram.disabled"
            },
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    pub fn rotate_telegram_service_token(
        &mut self,
        actor: &Principal,
        id: Uuid,
        token: &Secret,
    ) -> Result<()> {
        actor.admin()?;
        let config = self.read_telegram(id)?;
        let service = self.authenticate(token)?;
        if service.user_id != config.service_user_id
            || service.role != Role::Member
            || service.scope != Scope::Write
        {
            return Err(Error::Forbidden);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        tx.execute(
            "UPDATE telegram_channels SET service_token_id=?1 WHERE id=?2",
            params![service.token_id.to_string(), id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "telegram.service_token_rotated",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixture;
    const BOT: &str = "123456:ABCDEFGHIJKLMNOPQRSTUVWXYZ_123456";
    #[test]
    fn configuration_is_disabled_encrypted_and_rejects_admin_authority() {
        let (_dir, store, org, token) = fixture();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let session = db
            .create_session(&actor, None, "Channel session", false)
            .unwrap();
        let member = db
            .create_user(
                &actor,
                "channel-service",
                &Secret::new("service password test".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let setup = TelegramSetup {
            name: "reference",
            session_id: session.id,
            chat_id: 123,
            allowed_users: &[456],
            bot_token: &Secret::new(BOT.into()),
            service_token: &member,
            require_approval: true,
        };
        let configured = db.create_telegram(&actor, &setup).unwrap();
        let duplicate = TelegramSetup {
            name: "duplicate-bot",
            ..setup
        };
        assert!(matches!(
            db.create_telegram(&actor, &duplicate),
            Err(Error::Conflict)
        ));

        assert!(!configured.enabled);
        assert!(db.enabled_telegram_channels().unwrap().is_empty());
        assert!(db.telegram_runtime(configured.id).is_err());
        let ciphertext: Vec<u8> = db
            .conn
            .query_row("SELECT bot_token FROM telegram_channels", [], |r| r.get(0))
            .unwrap();
        assert!(
            !ciphertext
                .windows(BOT.len())
                .any(|bytes| bytes == BOT.as_bytes())
        );
        let bad = TelegramSetup {
            name: "bad-admin",
            service_token: &token,
            ..setup
        };
        assert!(matches!(
            db.create_telegram(&actor, &bad),
            Err(Error::Forbidden)
        ));
        db.set_telegram_enabled(&actor, configured.id, true)
            .unwrap();
        assert_eq!(
            db.telegram_runtime(configured.id)
                .unwrap()
                .bot_token
                .expose(),
            BOT
        );
        let service = db.authenticate(&member).unwrap();
        assert!(db.telegram_channels(&service).is_err());
        assert!(
            db.authenticate(&Secret::new(service.token_id.to_string()))
                .is_err()
        );
        db.revoke_token(&actor, service.token_id).unwrap();
        assert!(db.telegram_runtime(configured.id).is_err());
        db.set_telegram_enabled(&actor, configured.id, false)
            .unwrap();
        assert!(db.verify_audit().is_ok());
    }
    #[test]
    fn service_token_can_rotate_only_within_the_original_member_identity() {
        let (_dir, store, org, token) = fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let session = db.create_session(&owner, None, "Channel", false).unwrap();
        let service = db
            .create_user(
                &owner,
                "service",
                &Secret::new("service password test".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let channel = db
            .create_telegram(
                &owner,
                &TelegramSetup {
                    name: "rotation",
                    session_id: session.id,
                    chat_id: 1,
                    allowed_users: &[2],
                    bot_token: &Secret::new(BOT.into()),
                    service_token: &service,
                    require_approval: true,
                },
            )
            .unwrap();
        let service_actor = db.authenticate(&service).unwrap();
        let rotated = db.rotate_token(&service_actor).unwrap();
        db.rotate_telegram_service_token(&owner, channel.id, &rotated.token)
            .unwrap();
        db.set_telegram_enabled(&owner, channel.id, true).unwrap();
        assert!(db.telegram_runtime(channel.id).is_ok());
        let another = db
            .create_user(
                &owner,
                "another",
                &Secret::new("another password test".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        assert!(
            db.rotate_telegram_service_token(&owner, channel.id, &another)
                .is_err()
        );
        assert!(
            db.rotate_telegram_service_token(&owner, channel.id, &token)
                .is_err()
        );
    }
}
