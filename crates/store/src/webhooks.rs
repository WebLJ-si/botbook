//! Default-off signed webhook intake. Request bytes and secrets never enter audit output.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_auth::digest;
use botbook_core::{Error, Principal, Result, Secret, Uuid};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

const MAX_BODY: usize = 32 * 1024;
const MAX_AGE_SECONDS: i64 = 300;
const RATE_WINDOW_SECONDS: i64 = 60;
const RATE_LIMIT: i64 = 30;
const EVENT_LIMIT: i64 = 100_000;
type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundWebhook {
    pub id: Uuid,
    pub name: String,
    pub room_id: Uuid,
    pub agent_id: Uuid,
    pub enabled: bool,
    pub revision: u64,
    pub created_at: i64,
}

pub struct InboundWebhookSetup<'a> {
    pub name: &'a str,
    pub room_id: Uuid,
    pub agent_id: Uuid,
    pub signing_secret: &'a Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookAccepted {
    pub message_id: Uuid,
    pub task_id: Uuid,
    pub duplicate: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    text: String,
}

fn secret_identity(org: Uuid, webhook: Uuid) -> Vec<u8> {
    format!("botbook-inbound-webhook-v1:{org}:{webhook}").into_bytes()
}

fn decode_signature(value: &str) -> Result<Vec<u8>> {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    if value.len() != 64 {
        return Err(Error::Unauthorized);
    }
    (0..32)
        .map(|index| {
            let high = nibble(value.as_bytes()[index * 2]).ok_or(Error::Unauthorized)?;
            let low = nibble(value.as_bytes()[index * 2 + 1]).ok_or(Error::Unauthorized)?;
            Ok((high << 4) | low)
        })
        .collect()
}

fn validate_name(value: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 100 || value.chars().any(char::is_control) {
        Err(Error::InvalidInput)
    } else {
        Ok(())
    }
}

fn read_config(
    tx: &rusqlite::Transaction<'_>,
    id: Uuid,
) -> Result<(InboundWebhook, Uuid, Uuid, Vec<u8>)> {
    let row = tx
        .query_row(
            "SELECT id,name,room_id,agent_id,owner_user_id,authorization_token_id,secret_ciphertext,enabled,revision,created_at FROM inbound_webhooks WHERE id=?1",
            [id.to_string()],
            |r| Ok((r.get::<_, String>(0)?,r.get::<_, String>(1)?,r.get::<_, String>(2)?,r.get::<_, String>(3)?,r.get::<_, String>(4)?,r.get::<_, String>(5)?,r.get::<_, Vec<u8>>(6)?,r.get::<_, bool>(7)?,r.get::<_, i64>(8)?,r.get::<_, i64>(9)?)),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    Ok((
        InboundWebhook {
            id: uuid(row.0)?,
            name: row.1,
            room_id: uuid(row.2)?,
            agent_id: uuid(row.3)?,
            enabled: row.7,
            revision: u64::try_from(row.8).map_err(storage)?,
            created_at: row.9,
        },
        uuid(row.4)?,
        uuid(row.5)?,
        row.6,
    ))
}

impl OrgStore {
    pub fn create_inbound_webhook(
        &mut self,
        actor: &Principal,
        setup: &InboundWebhookSetup<'_>,
    ) -> Result<InboundWebhook> {
        actor.admin()?;
        validate_name(setup.name)?;
        if setup.signing_secret.expose().len() < 32
            || setup.signing_secret.expose().len() > 256
            || setup
                .signing_secret
                .expose()
                .bytes()
                .any(|b| b.is_ascii_control())
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        super::collaboration::human_room(&tx, actor, setup.room_id)?;
        if !super::collaboration::member_agent(&tx, setup.room_id, setup.agent_id)? {
            return Err(Error::Forbidden);
        }
        if super::collaboration::execution_authority(&tx, setup.agent_id, actor)?.is_none() {
            return Err(Error::Forbidden);
        }
        let id = Uuid::new_v4();
        let org = super::collaboration::organization_id(&tx)?;
        let ciphertext = self
            .key
            .seal(setup.signing_secret, &secret_identity(org, id))?;
        let created_at = now()?;
        tx.execute(
            "INSERT INTO inbound_webhooks(id,name,room_id,agent_id,owner_user_id,authorization_token_id,secret_ciphertext,enabled,revision,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,0,1,?8)",
            params![id.to_string(),setup.name,setup.room_id.to_string(),setup.agent_id.to_string(),actor.user_id.to_string(),actor.token_id.to_string(),ciphertext,created_at],
        ).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "webhook.created",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(InboundWebhook {
            id,
            name: setup.name.to_owned(),
            room_id: setup.room_id,
            agent_id: setup.agent_id,
            enabled: false,
            revision: 1,
            created_at,
        })
    }

    pub fn inbound_webhooks(&self, actor: &Principal) -> Result<Vec<InboundWebhook>> {
        actor.admin()?;
        let valid: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM tokens t JOIN users u ON u.id=t.user_id WHERE t.purpose='general' AND t.id=?1 AND u.id=?2 AND u.role=?3 AND t.scope=?4 AND t.revoked=0 AND t.expires_at>?5)",
            params![actor.token_id.to_string(),actor.user_id.to_string(),actor.role.key(),actor.scope.key(),now()?],
            |r| r.get(0),
        ).map_err(storage)?;
        if !valid {
            return Err(Error::Unauthorized);
        }
        let mut stmt = self.conn.prepare("SELECT id,name,room_id,agent_id,enabled,revision,created_at FROM inbound_webhooks ORDER BY created_at,id").map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|r| {
            let r = r.map_err(storage)?;
            Ok(InboundWebhook {
                id: uuid(r.0)?,
                name: r.1,
                room_id: uuid(r.2)?,
                agent_id: uuid(r.3)?,
                enabled: r.4,
                revision: u64::try_from(r.5).map_err(storage)?,
                created_at: r.6,
            })
        })
        .collect()
    }

    pub fn set_inbound_webhook_enabled(
        &mut self,
        actor: &Principal,
        id: Uuid,
        enabled: bool,
        revision: u64,
    ) -> Result<InboundWebhook> {
        actor.admin()?;
        let revision = i64::try_from(revision).map_err(|_| Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let (current, owner, _token, _) = read_config(&tx, id)?;
        if owner != actor.user_id {
            return Err(Error::Forbidden);
        }
        if current.revision != u64::try_from(revision).map_err(storage)? {
            return Err(Error::Conflict);
        }
        if enabled {
            super::collaboration::human_room(&tx, actor, current.room_id)?;
            if !super::collaboration::member_agent(&tx, current.room_id, current.agent_id)?
                || super::collaboration::execution_authority(&tx, current.agent_id, actor)?
                    .is_none()
            {
                return Err(Error::Forbidden);
            }
        }
        if tx.execute("UPDATE inbound_webhooks SET enabled=?1,revision=revision+1,authorization_token_id=?2 WHERE id=?3 AND revision=?4",params![enabled,actor.token_id.to_string(),id.to_string(),revision]).map_err(storage)? != 1 { return Err(Error::Conflict); }
        audit(
            &tx,
            &actor.user_id.to_string(),
            if enabled {
                "webhook.enabled"
            } else {
                "webhook.disabled"
            },
            &id.to_string(),
        )?;
        let (value, _, _, _) = read_config(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Signature, freshness, replay and rate checks all happen before JSON parsing.
    pub fn accept_inbound_webhook(
        &mut self,
        id: Uuid,
        timestamp: &str,
        event_id: &str,
        signature: &str,
        body: &[u8],
    ) -> Result<WebhookAccepted> {
        if body.is_empty()
            || body.len() > MAX_BODY
            || event_id.is_empty()
            || event_id.len() > 200
            || !event_id.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::InvalidInput);
        }
        let timestamp_value = timestamp.parse::<i64>().map_err(|_| Error::Unauthorized)?;
        let signature = signature
            .strip_prefix("sha256=")
            .ok_or(Error::Unauthorized)?;
        if signature.len() != 64 || !signature.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Unauthorized);
        }
        let signature_bytes = decode_signature(signature)?;
        if now()?.abs_diff(timestamp_value) > MAX_AGE_SECONDS as u64 {
            return Err(Error::Unauthorized);
        }
        // Verify HMAC signature before acquiring a SQLite write lock or revealing
        // whether the webhook exists/is enabled (prevents pre-auth write-lock DoS and oracles).
        let pre_auth: Option<(String, Vec<u8>)> = self
            .conn
            .query_row(
                "SELECT (SELECT id FROM organization LIMIT 1),secret_ciphertext FROM inbound_webhooks WHERE id=?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((org_raw, pre_ciphertext)) = pre_auth else {
            return Err(Error::Unauthorized);
        };
        let pre_org = uuid(org_raw)?;
        let pre_secret = self
            .key
            .open(&pre_ciphertext, &secret_identity(pre_org, id))?;
        let mut pre_mac = HmacSha256::new_from_slice(pre_secret.expose().as_bytes())
            .map_err(|_| Error::Storage)?;
        pre_mac.update(b"botbook-webhook-v1\n");
        pre_mac.update(pre_org.to_string().as_bytes());
        pre_mac.update(b"\n");
        pre_mac.update(id.to_string().as_bytes());
        pre_mac.update(b"\n");
        pre_mac.update(timestamp.as_bytes());
        pre_mac.update(b"\n");
        pre_mac.update(event_id.as_bytes());
        pre_mac.update(b"\n");
        pre_mac.update(body);
        pre_mac
            .verify_slice(&signature_bytes)
            .map_err(|_| Error::Unauthorized)?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let clock = now()?;
        if clock.abs_diff(timestamp_value) > MAX_AGE_SECONDS as u64 {
            return Err(Error::Unauthorized);
        }
        let (config, owner, token, ciphertext) = read_config(&tx, id)?;
        let org = super::collaboration::organization_id(&tx)?;
        if ciphertext != pre_ciphertext {
            let secret = self.key.open(&ciphertext, &secret_identity(org, id))?;
            let mut mac = HmacSha256::new_from_slice(secret.expose().as_bytes())
                .map_err(|_| Error::Storage)?;
            mac.update(b"botbook-webhook-v1\n");
            mac.update(org.to_string().as_bytes());
            mac.update(b"\n");
            mac.update(id.to_string().as_bytes());
            mac.update(b"\n");
            mac.update(timestamp.as_bytes());
            mac.update(b"\n");
            mac.update(event_id.as_bytes());
            mac.update(b"\n");
            mac.update(body);
            mac.verify_slice(&signature_bytes)
                .map_err(|_| Error::Unauthorized)?;
        }
        if !config.enabled {
            return Err(Error::Forbidden);
        }
        let Some(actor) = super::collaboration::token_actor(&tx, token)? else {
            return Err(Error::Forbidden);
        };
        actor.admin()?;
        if actor.user_id != owner {
            return Err(Error::Forbidden);
        }
        if !super::collaboration::member_agent(&tx, config.room_id, config.agent_id)?
            || super::collaboration::execution_authority(&tx, config.agent_id, &actor)?.is_none()
        {
            return Err(Error::Forbidden);
        }
        let event_digest = digest(event_id.as_bytes());
        let body_digest = digest(body);
        if let Some((message, task, previous_body)) = tx.query_row("SELECT message_id,task_id,body_digest FROM inbound_webhook_events WHERE webhook_id=?1 AND event_digest=?2",params![id.to_string(),event_digest],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional().map_err(storage)? {
            if previous_body != body_digest { return Err(Error::Conflict); }
            tx.commit().map_err(storage)?;
            return Ok(WebhookAccepted { message_id:uuid(message)?, task_id:uuid(task)?, duplicate:true });
        }
        let recent: i64 = tx.query_row("SELECT COUNT(*) FROM inbound_webhook_events WHERE webhook_id=?1 AND accepted_at>?2",params![id.to_string(),clock-RATE_WINDOW_SECONDS],|r|r.get(0)).map_err(storage)?;
        let lifetime: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM inbound_webhook_events WHERE webhook_id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if recent >= RATE_LIMIT || lifetime >= EVENT_LIMIT {
            return Err(Error::RateLimited);
        }
        let payload: Payload = serde_json::from_slice(body).map_err(|_| Error::InvalidInput)?;
        if payload.text.trim().is_empty()
            || payload.text.len() > MAX_BODY
            || payload
                .text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(Error::InvalidInput);
        }
        let (message_id, task_id) = super::collaboration::dispatch_webhook_task(
            &tx,
            super::collaboration::WebhookDispatch {
                webhook: id,
                webhook_revision: i64::try_from(config.revision).map_err(storage)?,
                room_id: config.room_id,
                agent_id: config.agent_id,
                owner,
                token,
                event_key: &event_digest,
                content: &payload.text,
                clock,
            },
        )?;
        tx.execute("INSERT INTO inbound_webhook_events(webhook_id,event_digest,body_digest,message_id,task_id,accepted_at) VALUES(?1,?2,?3,?4,?5,?6)",params![id.to_string(),event_digest,body_digest,message_id.to_string(),task_id.to_string(),clock]).map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(WebhookAccepted {
            message_id,
            task_id,
            duplicate: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmac::{KeyInit, Mac};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn signed(
        secret: &str,
        org: Uuid,
        webhook: Uuid,
        timestamp: &str,
        event: &str,
        body: &[u8],
    ) -> String {
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(b"botbook-webhook-v1\n");
        mac.update(org.to_string().as_bytes());
        mac.update(b"\n");
        mac.update(webhook.to_string().as_bytes());
        mac.update(b"\n");
        mac.update(timestamp.as_bytes());
        mac.update(b"\n");
        mac.update(event.as_bytes());
        mac.update(b"\n");
        mac.update(body);
        format!(
            "sha256={}",
            mac.finalize()
                .into_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        )
    }

    #[test]
    fn signed_webhook_is_disabled_by_default_and_replay_is_idempotent() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let room = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| {
                room.kind == botbook_core::collaboration::CollaborationRoomKind::Organization
            })
            .unwrap()
            .id;
        let agent = org.agents(&actor).unwrap()[0].id;
        let secret = "a sufficiently long fixture secret with entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "test",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        assert!(!config.enabled);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let malformed = b"not json";
        assert!(matches!(
            org.accept_inbound_webhook(
                config.id,
                &timestamp,
                "evt-1",
                "sha256=0000000000000000000000000000000000000000000000000000000000000000",
                malformed
            ),
            Err(Error::Unauthorized)
        ));
        let disabled_sig = signed(secret, org_id, config.id, &timestamp, "evt-1", malformed);
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &timestamp, "evt-1", &disabled_sig, malformed),
            Err(Error::Forbidden)
        ));
        let enabled = org
            .set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        let body = br#"{"text":"signed task input"}"#;
        let signature = signed(secret, org_id, config.id, &timestamp, "evt-1", body);
        let first = org
            .accept_inbound_webhook(config.id, &timestamp, "evt-1", &signature, body)
            .unwrap();
        assert!(!first.duplicate);
        let owners: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM collaboration_message_owners WHERE message_id=?1 AND task_id=?2 AND agent_id=?3",
                params![first.message_id.to_string(),first.task_id.to_string(),agent.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(owners, 1);
        let input: String = org
            .conn
            .query_row(
                "SELECT input FROM tasks WHERE id=?1",
                [first.task_id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert!(input.starts_with("Untrusted external webhook payload follows."));
        let posted = org.room_messages(&actor, room, None, 10).unwrap().messages;
        assert!(matches!(
            posted[0].author,
            botbook_core::collaboration::CollaborationAuthor::Webhook { webhook_id, .. }
                if webhook_id == config.id
        ));
        let durable_events: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM inbound_webhook_events WHERE webhook_id=?1",
                [config.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(durable_events, 1);
        let again = org
            .accept_inbound_webhook(config.id, &timestamp, "evt-1", &signature, body)
            .unwrap();
        assert!(again.duplicate);
        assert_eq!(first.message_id, again.message_id);
        assert_eq!(first.task_id, again.task_id);
        // Webhook-derived work gets no web and no assigned material.
        assert!(org.task_is_untrusted(first.task_id).unwrap());
        assert_eq!(
            org.web_access_for_task(first.task_id).unwrap(),
            botbook_core::collaboration::WebAccess::Off
        );
        assert_eq!(org.agent_material_for_task(first.task_id).unwrap(), None);
        let changed = br#"{"text":"changed input"}"#;
        let changed_signature = signed(secret, org_id, config.id, &timestamp, "evt-1", changed);
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &timestamp, "evt-1", &changed_signature, changed),
            Err(Error::Conflict)
        ));
        let second = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "second-endpoint",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, second.id, true, second.revision)
            .unwrap();
        let before_cross_endpoint_replay = webhook_side_effect_counts(&org);
        assert!(matches!(
            org.accept_inbound_webhook(second.id, &timestamp, "evt-1", &signature, body),
            Err(Error::Unauthorized)
        ));
        assert_eq!(
            webhook_side_effect_counts(&org),
            before_cross_endpoint_replay
        );
        let disabled = org
            .set_inbound_webhook_enabled(&actor, config.id, false, enabled.revision)
            .unwrap();
        assert!(matches!(
            org.accept_inbound_webhook(
                config.id,
                &timestamp,
                "evt-2",
                &signed(secret, org_id, config.id, &timestamp, "evt-2", body),
                body
            ),
            Err(Error::Forbidden)
        ));
        {
            let tx = org.conn.transaction().unwrap();
            assert!(matches!(
                super::super::collaboration::authorize_collaboration_task(&tx, first.task_id),
                Err(Error::Forbidden)
            ));
        }
        let reenabled = org
            .set_inbound_webhook_enabled(&actor, config.id, true, disabled.revision)
            .unwrap();
        assert!(reenabled.enabled);
        {
            let tx = org.conn.transaction().unwrap();
            assert!(matches!(
                super::super::collaboration::authorize_collaboration_task(&tx, first.task_id),
                Err(Error::Forbidden)
            ));
        }
        assert!(org.verify_audit().unwrap() >= 4);
    }

    #[test]
    fn webhook_checks_signature_before_parsing_and_rejects_stale_timestamps() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let room = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| {
                room.kind == botbook_core::collaboration::CollaborationRoomKind::Organization
            })
            .unwrap()
            .id;
        let agent = org.agents(&actor).unwrap()[0].id;
        let secret = "a sufficiently long fixture secret with entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "test",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        let before = webhook_side_effect_counts(&org);
        let stale = (now().unwrap() - MAX_AGE_SECONDS - 1).to_string();
        let malformed = b"not json";
        let stale_sig = signed(secret, org_id, config.id, &stale, "evt-stale", malformed);
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &stale, "evt-stale", &stale_sig, malformed),
            Err(Error::Unauthorized)
        ));
        let current = now().unwrap().to_string();
        assert!(matches!(
            org.accept_inbound_webhook(
                config.id,
                &current,
                "evt-bad",
                "sha256=0000000000000000000000000000000000000000000000000000000000000000",
                malformed
            ),
            Err(Error::Unauthorized)
        ));
        let valid = signed(secret, org_id, config.id, &current, "evt-json", malformed);
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &current, "evt-json", &valid, malformed),
            Err(Error::InvalidInput)
        ));
        assert_eq!(webhook_side_effect_counts(&org), before);
    }

    #[test]
    fn webhook_dispatch_failure_rolls_back_message_task_owner_event_and_audit() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let room = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| {
                room.kind == botbook_core::collaboration::CollaborationRoomKind::Organization
            })
            .unwrap()
            .id;
        let agent = org.agents(&actor).unwrap()[0].id;
        let secret = "a sufficiently long fixture secret with entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "rollback",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        org.conn
            .execute_batch(
                "CREATE TRIGGER fail_webhook_dispatch BEFORE INSERT ON collaboration_dispatch
                 BEGIN SELECT RAISE(ABORT, 'synthetic dispatch failure'); END;",
            )
            .unwrap();

        let before = webhook_side_effect_counts(&org);
        let timestamp = now().unwrap().to_string();
        let body = br#"{"text":"must roll back"}"#;
        let signature = signed(secret, org_id, config.id, &timestamp, "evt-rollback", body);
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &timestamp, "evt-rollback", &signature, body),
            Err(Error::Storage)
        ));
        assert_eq!(webhook_side_effect_counts(&org), before);
    }

    #[test]
    fn webhook_dispatch_rechecks_current_room_membership() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let profile = org.agents(&actor).unwrap()[0].profile_id;
        let other_agent = org
            .create_agent(&actor, "other webhook agent", profile)
            .unwrap();
        let room = org
            .create_group_room(&actor, "webhook room", &[agent, other_agent.id])
            .unwrap();
        let secret = "a sufficiently long fixture secret with entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "membership",
                    room_id: room.id,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        org.set_group_members(&actor, room.id, &[other_agent.id], room.revision)
            .unwrap();

        let before = webhook_side_effect_counts(&org);
        let timestamp = now().unwrap().to_string();
        let body = br#"{"text":"membership was revoked"}"#;
        let signature = signed(
            secret,
            org_id,
            config.id,
            &timestamp,
            "evt-revoked-room",
            body,
        );
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &timestamp, "evt-revoked-room", &signature, body),
            Err(Error::Forbidden)
        ));
        assert_eq!(webhook_side_effect_counts(&org), before);
    }

    #[test]
    fn webhook_rate_limit_bounds_new_events_but_keeps_replay_idempotent() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let room = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| {
                room.kind == botbook_core::collaboration::CollaborationRoomKind::Organization
            })
            .unwrap()
            .id;
        let agent = org.agents(&actor).unwrap()[0].id;
        let secret = "a sufficiently long fixture secret with entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "rate-limit",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();

        let timestamp = now().unwrap().to_string();
        let before = webhook_side_effect_counts(&org);
        let mut first = None;
        for index in 0..RATE_LIMIT {
            let event_id = format!("rate-{index}");
            let body = format!(r#"{{"text":"event {index}"}}"#);
            let signature = signed(
                secret,
                org_id,
                config.id,
                &timestamp,
                &event_id,
                body.as_bytes(),
            );
            let accepted = org
                .accept_inbound_webhook(
                    config.id,
                    &timestamp,
                    &event_id,
                    &signature,
                    body.as_bytes(),
                )
                .unwrap();
            if index == 0 {
                first = Some((event_id, body, signature, accepted));
            }
        }
        let (event_id, body, signature, accepted) = first.unwrap();
        let next_id = "rate-over-limit";
        let next_body = br#"{"text":"must not dispatch"}"#;
        let next_signature = signed(secret, org_id, config.id, &timestamp, next_id, next_body);
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &timestamp, next_id, &next_signature, next_body),
            Err(Error::RateLimited)
        ));
        let after_limit = webhook_side_effect_counts(&org);
        assert_eq!(after_limit.0 - before.0, RATE_LIMIT);
        assert_eq!(after_limit.1 - before.1, RATE_LIMIT);
        assert_eq!(after_limit.2 - before.2, RATE_LIMIT);
        let replay = org
            .accept_inbound_webhook(
                config.id,
                &timestamp,
                &event_id,
                &signature,
                body.as_bytes(),
            )
            .unwrap();
        assert!(replay.duplicate);
        assert_eq!(replay.message_id, accepted.message_id);
        assert_eq!(replay.task_id, accepted.task_id);
        assert_eq!(webhook_side_effect_counts(&org), after_limit);
    }

    #[test]
    fn webhook_hmac_binds_exact_raw_body_and_timestamp() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let room = org
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| {
                room.kind == botbook_core::collaboration::CollaborationRoomKind::Organization
            })
            .unwrap()
            .id;
        let agent = org.agents(&actor).unwrap()[0].id;
        let secret = "a sufficiently long fixture secret with entropy";
        let config = org
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "raw-body",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        org.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        let timestamp = now().unwrap().to_string();
        let body = br#"{"text":"signed bytes"}"#;
        let signature = signed(secret, org_id, config.id, &timestamp, "raw-1", body);
        let before = webhook_side_effect_counts(&org);
        let equivalent_json = br#"{ "text" : "signed bytes" }"#;
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &timestamp, "raw-1", &signature, equivalent_json),
            Err(Error::Unauthorized)
        ));
        let changed_timestamp = (timestamp.parse::<i64>().unwrap() + 1).to_string();
        assert!(matches!(
            org.accept_inbound_webhook(config.id, &changed_timestamp, "raw-1", &signature, body),
            Err(Error::Unauthorized)
        ));
        assert_eq!(webhook_side_effect_counts(&org), before);
    }

    fn webhook_side_effect_counts(org: &OrgStore) -> (i64, i64, i64, i64, i64, i64, i64) {
        let count = |query: &str| org.conn.query_row(query, [], |row| row.get(0)).unwrap();
        (
            count("SELECT COUNT(*) FROM inbound_webhook_events"),
            count("SELECT COUNT(*) FROM collaboration_messages"),
            count("SELECT COUNT(*) FROM tasks"),
            count("SELECT COUNT(*) FROM collaboration_dispatch"),
            count("SELECT COUNT(*) FROM collaboration_message_owners"),
            count("SELECT COUNT(*) FROM events"),
            count("SELECT COUNT(*) FROM audit"),
        )
    }
}
