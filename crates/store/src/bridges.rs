//! Explicit human-authorized message exchange. Foreign content is pending review, never execution.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_auth::{digest, new_token};
use botbook_core::{
    Error, Principal, Result, Secret, Uuid,
    collaboration::{BridgeEnvelope, CollaborationAuthor},
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;

#[derive(Debug)]
pub struct BridgeGrant {
    pub token_id: Uuid,
    pub token: Secret,
    pub expires_at: i64,
}
#[derive(Debug, Serialize)]
pub struct BridgeInbox {
    pub bridge_id: Uuid,
    pub envelope: BridgeEnvelope,
    pub state: String,
    pub reviewed_by: Option<Uuid>,
    pub room_id: Option<Uuid>,
    pub room_message_id: Option<Uuid>,
}
#[derive(Debug, Serialize)]
pub struct BridgeOutbox {
    pub bridge_id: Uuid,
    pub envelope: BridgeEnvelope,
    pub state: String,
    pub attempts: i64,
}
#[derive(Debug)]
pub struct BridgeSend {
    pub envelope: BridgeEnvelope,
    pub origin: String,
    pub token: Secret,
    pub additional_ca_pem: Option<String>,
}

fn binding(id: Uuid) -> String {
    format!("botbook/organization-bridge/receiver-token/v1/{id}")
}
fn admin(tx: &Transaction<'_>, actor: &Principal) -> Result<()> {
    actor.admin()?;
    validate_actor(tx, actor)
}
fn local_node(tx: &Transaction<'_>) -> Result<(Uuid, Uuid)> {
    let pair: Option<(String, String)> = tx
        .query_row(
            "SELECT organization_id,node_id FROM organization_node_binding WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let (org, node) = pair.ok_or(Error::Forbidden)?;
    Ok((uuid(org)?, uuid(node)?))
}
fn approved(tx: &Transaction<'_>, bridge: Uuid) -> Result<(Uuid, Uuid)> {
    let pair: Option<(String,String)> = tx.query_row("SELECT destination_organization_id,destination_node_id FROM cross_organization_bridges WHERE id=?1 AND enabled=1 AND approved_by IS NOT NULL AND approved_at IS NOT NULL AND EXISTS(SELECT 1 FROM json_each(capabilities) WHERE value='manual_messages')",[bridge.to_string()],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(storage)?;
    let (org, node) = pair.ok_or(Error::Forbidden)?;
    Ok((uuid(org)?, uuid(node)?))
}

fn inbox(tx: &Transaction<'_>, id: Uuid) -> Result<BridgeInbox> {
    let row: (String,String,String,Option<String>,Option<String>,Option<String>)=tx.query_row("SELECT bridge_id,envelope,state,reviewed_by,room_id,room_message_id FROM bridge_inbox WHERE message_id=?1",[id.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional().map_err(storage)?.ok_or(Error::NotFound)?;
    Ok(BridgeInbox {
        bridge_id: uuid(row.0)?,
        envelope: serde_json::from_str(&row.1).map_err(storage)?,
        state: row.2,
        reviewed_by: row.3.map(uuid).transpose()?,
        room_id: row.4.map(uuid).transpose()?,
        room_message_id: row.5.map(uuid).transpose()?,
    })
}
fn outbox(tx: &Transaction<'_>, id: Uuid) -> Result<BridgeOutbox> {
    let row: (String, String, String, i64) = tx
        .query_row(
            "SELECT bridge_id,envelope,state,attempts FROM bridge_outbox WHERE message_id=?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    Ok(BridgeOutbox {
        bridge_id: uuid(row.0)?,
        envelope: serde_json::from_str(&row.1).map_err(storage)?,
        state: row.2,
        attempts: row.3,
    })
}
/// Unreviewed messages one bridge may hold; all of them fit in one inbox listing.
const MAX_PENDING_PER_BRIDGE: i64 = 100;

impl OrgStore {
    /// Mint only a dedicated, hash-only receiver credential. It is unusable at ordinary API routes.
    pub fn issue_bridge_grant(
        &mut self,
        actor: &Principal,
        bridge: Uuid,
        expires_at: i64,
    ) -> Result<BridgeGrant> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let source = approved(&tx, bridge)?;
        let destination = local_node(&tx)?;
        let parent_expiry: i64 = tx
            .query_row(
                "SELECT expires_at FROM tokens WHERE id=?1",
                [actor.token_id.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if expires_at <= now()?
            || expires_at > parent_expiry
            || source.0 == destination.0
            || source.1 == destination.1
        {
            return Err(Error::InvalidInput);
        }
        let token = new_token();
        let id = Uuid::new_v4();
        tx.execute("INSERT INTO tokens(id,hash,user_id,scope,expires_at,purpose) VALUES(?1,?2,?3,'write',?4,'bridge')",params![id.to_string(),digest(token.expose().as_bytes()),actor.user_id.to_string(),expires_at]).map_err(storage)?;
        tx.execute("INSERT INTO bridge_receiver_grants(token_id,bridge_id,issuer_token_id,source_organization_id,source_node_id,destination_organization_id,destination_node_id) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![id.to_string(),bridge.to_string(),actor.token_id.to_string(),source.0.to_string(),source.1.to_string(),destination.0.to_string(),destination.1.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.receiver_grant_issued",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(BridgeGrant {
            token_id: id,
            token,
            expires_at,
        })
    }
    pub fn revoke_bridge_grant(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        if tx
            .execute(
                "UPDATE bridge_receiver_grants SET revoked=1 WHERE token_id=?1",
                [id.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::NotFound);
        }
        tx.execute(
            "UPDATE tokens SET revoked=1 WHERE id=?1 AND purpose='bridge'",
            [id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.receiver_grant_revoked",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    pub fn receive_bridge_message(
        &mut self,
        token: &Secret,
        envelope: &BridgeEnvelope,
    ) -> Result<BridgeInbox> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let time = now()?;
        // Recheck the minting human's present authority, not just the delegated token hash.
        let row:Option<(String,String,String,String,String,String)>=tx.query_row("SELECT g.bridge_id,g.source_organization_id,g.source_node_id,g.destination_organization_id,g.destination_node_id,t.id FROM bridge_receiver_grants g JOIN tokens t ON t.id=g.token_id JOIN tokens p ON p.id=g.issuer_token_id JOIN users u ON u.id=p.user_id WHERE t.hash=?1 AND t.purpose='bridge' AND t.scope='write' AND t.revoked=0 AND t.expires_at>?2 AND g.revoked=0 AND p.purpose='general' AND p.revoked=0 AND p.expires_at>?2 AND p.scope='admin' AND p.user_id=t.user_id AND u.role IN ('owner','admin')",params![digest(token.expose().as_bytes()),time],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional().map_err(storage)?;
        let row = row.ok_or(Error::Unauthorized)?;
        let bridge = uuid(row.0)?;
        let source = approved(&tx, bridge)?;
        let destination = local_node(&tx)?;
        if source != (envelope.source_organization_id, envelope.source_node_id)
            || destination
                != (
                    envelope.destination_organization_id,
                    envelope.destination_node_id,
                )
            || source != (uuid(row.1)?, uuid(row.2)?)
            || destination != (uuid(row.3)?, uuid(row.4)?)
        {
            return Err(Error::Forbidden);
        }
        envelope.validate(time)?;
        let encoded = serde_json::to_string(envelope).map_err(storage)?;
        let old: Option<String> = tx
            .query_row(
                "SELECT envelope FROM bridge_inbox WHERE message_id=?1",
                [envelope.message_id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(old) = old {
            if old != encoded {
                return Err(Error::Conflict);
            }
        } else {
            let pending: i64 = tx
                .query_row(
                    "SELECT count(*) FROM bridge_inbox WHERE bridge_id=?1 AND state='pending_review'",
                    [bridge.to_string()],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if pending >= MAX_PENDING_PER_BRIDGE {
                return Err(Error::RateLimited);
            }
            tx.execute("INSERT INTO bridge_inbox(message_id,bridge_id,envelope,received_at) VALUES(?1,?2,?3,?4)",params![envelope.message_id.to_string(),bridge.to_string(),encoded,time]).map_err(storage)?;
            audit(
                &tx,
                &row.5,
                "bridge.message_received",
                &envelope.message_id.to_string(),
            )?;
        }
        let result = inbox(&tx, envelope.message_id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    pub fn bridge_inbox(&self, actor: &Principal) -> Result<Vec<BridgeInbox>> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        admin(&tx, actor)?;
        let mut stmt=tx.prepare("SELECT message_id FROM bridge_inbox ORDER BY state='pending_review' DESC,received_at DESC,message_id LIMIT 100").map_err(storage)?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        ids.into_iter().map(|id| inbox(&tx, uuid(id)?)).collect()
    }
    /// Acceptance and publication are one transaction. The message keeps its foreign origin.
    pub fn review_bridge_message(
        &mut self,
        actor: &Principal,
        id: Uuid,
        room: Option<Uuid>,
    ) -> Result<BridgeInbox> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let item = inbox(&tx, id)?;
        let desired = if room.is_some() {
            "accepted"
        } else {
            "rejected"
        };
        if item.state != "pending_review" {
            if item.state == desired && item.room_id == room {
                return Ok(item);
            }
            return Err(Error::Conflict);
        }
        let message = if let Some(room) = room {
            super::collaboration::human_room(&tx, actor, room)?;
            Some(
                super::collaboration::post(
                    &tx,
                    room,
                    CollaborationAuthor::Bridge {
                        bridge_id: item.bridge_id,
                        reviewed_by: actor.user_id,
                    },
                    &format!("bridge:{id}"),
                    &item.envelope.content,
                    None,
                    Some(actor.token_id),
                )?
                .id,
            )
        } else {
            None
        };
        tx.execute("UPDATE bridge_inbox SET state=?1,reviewed_by=?2,reviewed_at=?3,room_id=?4,room_message_id=?5 WHERE message_id=?6",params![desired,actor.user_id.to_string(),now()?,room.map(|v|v.to_string()),message.map(|v|v.to_string()),id.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.message_reviewed",
            &id.to_string(),
        )?;
        let result = inbox(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    pub fn configure_bridge_target(
        &mut self,
        actor: &Principal,
        bridge: Uuid,
        origin: &str,
        token: &Secret,
        additional_ca_pem: Option<&str>,
    ) -> Result<()> {
        let url = url::Url::parse(origin).map_err(|_| Error::InvalidInput)?;
        if origin.len() > 2048
            || !origin.starts_with("https://")
            || origin
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
            || origin.contains(['@', '\\'])
            || url.port() == Some(0)
            || url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || token.expose().len() < 20
            || token.expose().len() > 256
            || token.expose().chars().any(char::is_control)
            || additional_ca_pem.is_some_and(|v| v.len() > 65536 || v.trim().is_empty())
        {
            return Err(Error::InvalidInput);
        }
        let encrypted = self.key.seal(token, binding(bridge).as_bytes())?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        // Configuration is explicit; an enabled approval and immutable node binding are prerequisite.
        approved(&tx, bridge)?;
        local_node(&tx)?;
        tx.execute("INSERT INTO bridge_targets(bridge_id,origin,additional_ca_pem,receiver_token,configured_by) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(bridge_id) DO UPDATE SET origin=excluded.origin,additional_ca_pem=excluded.additional_ca_pem,receiver_token=excluded.receiver_token,configured_by=excluded.configured_by",params![bridge.to_string(),url.origin().ascii_serialization(),additional_ca_pem,encrypted,actor.user_id.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.target_configured",
            &bridge.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    pub fn prepare_bridge_message(
        &mut self,
        actor: &Principal,
        bridge: Uuid,
        key: &str,
        content: &str,
        ttl_seconds: u32,
    ) -> Result<BridgeOutbox> {
        if key.is_empty()
            || key.len() > 128
            || key.chars().any(char::is_control)
            || ttl_seconds == 0
            || ttl_seconds > 3600
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let destination = approved(&tx, bridge)?;
        let source = local_node(&tx)?;
        let previous: Option<String> = tx
            .query_row(
                "SELECT message_id FROM bridge_outbox WHERE created_by=?1 AND idempotency_key=?2",
                params![actor.user_id.to_string(), key],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(id) = previous {
            let old = outbox(&tx, uuid(id)?)?;
            if old.bridge_id != bridge
                || old.envelope.content != content
                || old.envelope.expires_at - old.envelope.created_at != i64::from(ttl_seconds)
            {
                return Err(Error::Conflict);
            }
            return Ok(old);
        }
        let configured: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM bridge_targets WHERE bridge_id=?1)",
                [bridge.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !configured {
            return Err(Error::Forbidden);
        }
        let time = now()?;
        let envelope = BridgeEnvelope {
            message_id: Uuid::new_v4(),
            source_organization_id: source.0,
            source_node_id: source.1,
            destination_organization_id: destination.0,
            destination_node_id: destination.1,
            content: content.into(),
            created_at: time,
            expires_at: time + i64::from(ttl_seconds),
        };
        envelope.validate(time)?;
        tx.execute("INSERT INTO bridge_outbox(message_id,bridge_id,envelope,created_by,authorization_token_id,idempotency_key,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![envelope.message_id.to_string(),bridge.to_string(),serde_json::to_string(&envelope).map_err(storage)?,actor.user_id.to_string(),actor.token_id.to_string(),key,time]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.message_prepared",
            &envelope.message_id.to_string(),
        )?;
        let result = outbox(&tx, envelope.message_id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    pub fn bridge_outbox(&self, actor: &Principal) -> Result<Vec<BridgeOutbox>> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        admin(&tx, actor)?;
        let mut stmt=tx.prepare("SELECT message_id FROM bridge_outbox ORDER BY updated_at DESC,message_id LIMIT 100").map_err(storage)?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        ids.into_iter().map(|id| outbox(&tx, uuid(id)?)).collect()
    }
    /// The durable claim commits BEFORE callers may perform the single HTTPS attempt.
    pub fn claim_bridge_message(&mut self, actor: &Principal, id: Uuid) -> Result<BridgeSend> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let item = outbox(&tx, id)?;
        if item.state != "ready" {
            return Err(Error::Conflict);
        }
        let destination = approved(&tx, item.bridge_id)?;
        let source = local_node(&tx)?;
        if destination
            != (
                item.envelope.destination_organization_id,
                item.envelope.destination_node_id,
            )
            || source
                != (
                    item.envelope.source_organization_id,
                    item.envelope.source_node_id,
                )
        {
            return Err(Error::Forbidden);
        }
        item.envelope.validate(now()?)?;
        let permitted:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bridge_outbox b JOIN tokens t ON t.id=b.authorization_token_id JOIN users u ON u.id=t.user_id WHERE b.message_id=?1 AND t.purpose='general' AND t.user_id=b.created_by AND t.revoked=0 AND t.expires_at>?2 AND t.scope='admin' AND u.role IN ('owner','admin'))",params![id.to_string(),now()?],|r|r.get(0)).map_err(storage)?;
        if !permitted {
            return Err(Error::Forbidden);
        }
        let (origin,encrypted,additional_ca_pem):(String,Vec<u8>,Option<String>)=tx.query_row("SELECT origin,receiver_token,additional_ca_pem FROM bridge_targets WHERE bridge_id=?1",[item.bridge_id.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(storage)?.ok_or(Error::Forbidden)?;
        let token = self
            .key
            .open(&encrypted, binding(item.bridge_id).as_bytes())?;
        tx.execute("UPDATE bridge_outbox SET state='inflight',attempts=attempts+1,updated_at=?1,claimed_user_id=?2,claimed_token_id=?3 WHERE message_id=?4",params![now()?,actor.user_id.to_string(),actor.token_id.to_string(),id.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.message_claimed",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(BridgeSend {
            envelope: item.envelope,
            origin,
            token,
            additional_ca_pem,
        })
    }
    /// Trusted transport finalization only. After an HTTP side effect, revocation must not erase
    /// delivery evidence; match the exact previously committed claimant instead of issuing authority.
    pub fn finish_bridge_message(
        &mut self,
        actor: &Principal,
        id: Uuid,
        delivered: bool,
    ) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let state = if delivered { "delivered" } else { "uncertain" };
        if tx.execute("UPDATE bridge_outbox SET state=?1,updated_at=?2 WHERE message_id=?3 AND state='inflight' AND claimed_user_id=?4 AND claimed_token_id=?5",params![state,now()?,id.to_string(),actor.user_id.to_string(),actor.token_id.to_string()]).map_err(storage)?!=1{return Err(Error::Conflict);}
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.message_attempt_finished",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    /// Explicit operator retry only. Receiver deduplication makes a replay with the same ID safe.
    pub fn retry_bridge_message(&mut self, actor: &Principal, id: Uuid) -> Result<BridgeOutbox> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        let item = outbox(&tx, id)?;
        approved(&tx, item.bridge_id)?;
        item.envelope.validate(now()?)?;
        if item.state != "uncertain" {
            return Err(Error::Conflict);
        }
        tx.execute("UPDATE bridge_outbox SET state='ready',updated_at=?1,claimed_user_id=NULL,claimed_token_id=NULL WHERE message_id=?2",params![now()?,id.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.message_retry_authorized",
            &id.to_string(),
        )?;
        let result = outbox(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    /// Manual reconciliation after inspecting the receiver journal; this never sends a message.
    pub fn reconcile_bridge_message(
        &mut self,
        actor: &Principal,
        id: Uuid,
    ) -> Result<BridgeOutbox> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        admin(&tx, actor)?;
        if tx.execute("UPDATE bridge_outbox SET state='delivered',updated_at=?1 WHERE message_id=?2 AND state='uncertain'",params![now()?,id.to_string()]).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "bridge.message_reconciled_delivered",
            &id.to_string(),
        )?;
        let result = outbox(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    /// Call once during daemon recovery under the exclusive process lock, never on every open.
    pub fn recover_bridge_messages(&mut self) -> Result<usize> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let count = tx
            .execute(
                "UPDATE bridge_outbox SET state='uncertain',updated_at=?1 WHERE state='inflight'",
                [now()?],
            )
            .map_err(storage)?;
        if count > 0 {
            audit(&tx, "system", "bridge.inflight_recovered", "outbox")?;
        }
        tx.commit().map_err(storage)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope, collaboration::BridgeCapability};
    struct Fixture {
        _dir: tempfile::TempDir,
        source: OrgStore,
        destination: OrgStore,
        source_owner: Principal,
        destination_owner: Principal,
        source_bridge: Uuid,
        destination_bridge: Uuid,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let a = crate::Store::new(dir.path().join("source")).unwrap();
            let b = crate::Store::new(dir.path().join("destination")).unwrap();
            let password = Secret::new("isolated fixture owner password".into());
            let (a_id, a_token) = a.bootstrap("Source", "owner", &password).unwrap();
            let (b_id, b_token) = b.bootstrap("Destination", "owner", &password).unwrap();
            let mut source = a.open(a_id).unwrap();
            let mut destination = b.open(b_id).unwrap();
            let source_owner = source.authenticate(&a_token).unwrap();
            let destination_owner = destination.authenticate(&b_token).unwrap();
            let a_node = Uuid::new_v4();
            let b_node = Uuid::new_v4();
            source
                .bind_organization_node(&source_owner, a_node, "source machine")
                .unwrap();
            destination
                .bind_organization_node(&destination_owner, b_node, "destination machine")
                .unwrap();
            let source_bridge = source
                .create_cross_organization_bridge(
                    &source_owner,
                    b_id,
                    b_node,
                    &[BridgeCapability::ManualMessages],
                )
                .unwrap()
                .id;
            let destination_bridge = destination
                .create_cross_organization_bridge(
                    &destination_owner,
                    a_id,
                    a_node,
                    &[BridgeCapability::ManualMessages],
                )
                .unwrap()
                .id;
            Self {
                _dir: dir,
                source,
                destination,
                source_owner,
                destination_owner,
                source_bridge,
                destination_bridge,
            }
        }
        fn enable(&mut self) {
            self.source
                .set_cross_organization_bridge_enabled(
                    &self.source_owner,
                    self.source_bridge,
                    true,
                    0,
                )
                .unwrap();
            self.destination
                .set_cross_organization_bridge_enabled(
                    &self.destination_owner,
                    self.destination_bridge,
                    true,
                    0,
                )
                .unwrap();
        }
        fn setup(&mut self) -> BridgeGrant {
            self.enable();
            let grant = self
                .destination
                .issue_bridge_grant(
                    &self.destination_owner,
                    self.destination_bridge,
                    now().unwrap() + 3600,
                )
                .unwrap();
            self.source
                .configure_bridge_target(
                    &self.source_owner,
                    self.source_bridge,
                    "https://destination.example",
                    &grant.token,
                    None,
                )
                .unwrap();
            grant
        }
        fn prepare(&mut self, key: &str) -> BridgeOutbox {
            self.source
                .prepare_bridge_message(
                    &self.source_owner,
                    self.source_bridge,
                    key,
                    "Untrusted foreign content",
                    3600,
                )
                .unwrap()
        }
    }
    #[test]
    fn bilateral_default_deny_and_dedicated_audience_cannot_become_general_tokens() {
        let mut f = Fixture::new();
        assert!(matches!(
            f.destination.issue_bridge_grant(
                &f.destination_owner,
                f.destination_bridge,
                now().unwrap() + 60
            ),
            Err(Error::Forbidden)
        ));
        f.enable();
        assert!(matches!(
            f.destination
                .issue_bridge_grant(&f.destination_owner, f.destination_bridge, i64::MAX),
            Err(Error::InvalidInput)
        ));
        let grant = f
            .destination
            .issue_bridge_grant(
                &f.destination_owner,
                f.destination_bridge,
                now().unwrap() + 3600,
            )
            .unwrap();
        assert!(matches!(
            f.destination.authenticate(&grant.token),
            Err(Error::Unauthorized)
        ));
        assert!(
            f.destination
                .conn
                .execute(
                    "UPDATE tokens SET purpose='general' WHERE id=?1",
                    [grant.token_id.to_string()]
                )
                .is_err()
        );
        f.source
            .configure_bridge_target(
                &f.source_owner,
                f.source_bridge,
                "https://destination.example",
                &grant.token,
                None,
            )
            .unwrap();
        let message = f.prepare("bilateral");
        let mut wrong = message.envelope.clone();
        wrong.destination_node_id = Uuid::new_v4();
        assert!(matches!(
            f.destination.receive_bridge_message(&grant.token, &wrong),
            Err(Error::Forbidden)
        ));
        wrong = message.envelope.clone();
        wrong.source_node_id = Uuid::new_v4();
        assert!(matches!(
            f.destination.receive_bridge_message(&grant.token, &wrong),
            Err(Error::Forbidden)
        ));
        f.destination
            .set_cross_organization_bridge_enabled(
                &f.destination_owner,
                f.destination_bridge,
                false,
                1,
            )
            .unwrap();
        assert!(matches!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope),
            Err(Error::Forbidden)
        ));
        f.source
            .set_cross_organization_bridge_enabled(&f.source_owner, f.source_bridge, false, 1)
            .unwrap();
        assert!(matches!(
            f.source
                .claim_bridge_message(&f.source_owner, message.envelope.message_id),
            Err(Error::Forbidden)
        ));
        f.destination
            .conn
            .execute(
                "DELETE FROM bridge_receiver_grants WHERE token_id=?1",
                [grant.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            f.destination.authenticate(&grant.token),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope),
            Err(Error::Unauthorized)
        ));
    }
    #[test]
    fn a_full_review_queue_refuses_new_messages_but_still_acknowledges_resends() {
        let mut f = Fixture::new();
        let grant = f.setup();
        let message = f.prepare("flood");
        let mut next = message.envelope.clone();
        for _ in 0..MAX_PENDING_PER_BRIDGE {
            next.message_id = Uuid::new_v4();
            f.destination
                .receive_bridge_message(&grant.token, &next)
                .unwrap();
        }
        let mut extra = next.clone();
        extra.message_id = Uuid::new_v4();
        assert!(matches!(
            f.destination.receive_bridge_message(&grant.token, &extra),
            Err(Error::RateLimited)
        ));
        f.destination
            .receive_bridge_message(&grant.token, &next)
            .unwrap();
        f.destination
            .review_bridge_message(&f.destination_owner, next.message_id, None)
            .unwrap();
        f.destination
            .receive_bridge_message(&grant.token, &extra)
            .unwrap();
        let listed = f.destination.bridge_inbox(&f.destination_owner).unwrap();
        assert!(listed.iter().all(|item| item.state == "pending_review"));
    }

    #[test]
    fn inbox_deduplicates_and_only_manual_review_publishes_human_authored_provenance() {
        let mut f = Fixture::new();
        let grant = f.setup();
        let message = f.prepare("manual");
        let id = message.envelope.message_id;
        let first = f
            .destination
            .receive_bridge_message(&grant.token, &message.envelope)
            .unwrap();
        assert_eq!(first.state, "pending_review");
        assert_eq!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope)
                .unwrap()
                .state,
            "pending_review"
        );
        let mut changed = message.envelope.clone();
        changed.content = "Changed payload".into();
        assert!(matches!(
            f.destination.receive_bridge_message(&grant.token, &changed),
            Err(Error::Conflict)
        ));
        let rooms = f
            .destination
            .collaboration_rooms(&f.destination_owner)
            .unwrap();
        let room = rooms[0].id;
        assert!(
            f.destination
                .room_messages(&f.destination_owner, room, None, 100)
                .unwrap()
                .messages
                .is_empty()
        );
        let accepted = f
            .destination
            .review_bridge_message(&f.destination_owner, id, Some(room))
            .unwrap();
        assert_eq!(accepted.state, "accepted");
        assert_eq!(accepted.room_id, Some(room));
        assert_eq!(accepted.reviewed_by, Some(f.destination_owner.user_id));
        let history = f
            .destination
            .room_messages(&f.destination_owner, room, None, 100)
            .unwrap();
        assert_eq!(history.messages.len(), 1);
        assert_eq!(Some(history.messages[0].id), accepted.room_message_id);
        assert_eq!(
            history.messages[0].author,
            CollaborationAuthor::Bridge {
                bridge_id: accepted.bridge_id,
                reviewed_by: f.destination_owner.user_id
            }
        );
        assert_eq!(
            f.destination
                .review_bridge_message(&f.destination_owner, id, Some(room))
                .unwrap()
                .room_message_id,
            accepted.room_message_id
        );
        assert!(matches!(
            f.destination
                .review_bridge_message(&f.destination_owner, id, None),
            Err(Error::Conflict)
        ));
        assert_eq!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope)
                .unwrap()
                .state,
            "accepted"
        );
        assert!(f.destination.verify_audit().is_ok());
    }
    #[test]
    fn issuer_revocation_role_and_credential_revocation_are_enforced_on_every_receive() {
        let mut f = Fixture::new();
        let grant = f.setup();
        let message = f.prepare("authority");
        f.destination
            .conn
            .execute(
                "UPDATE users SET role='member' WHERE id=?1",
                [f.destination_owner.user_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope),
            Err(Error::Unauthorized)
        ));
        f.destination
            .conn
            .execute(
                "UPDATE users SET role='owner' WHERE id=?1",
                [f.destination_owner.user_id.to_string()],
            )
            .unwrap();
        f.destination
            .conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [f.destination_owner.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope),
            Err(Error::Unauthorized)
        ));
        f.destination
            .conn
            .execute(
                "UPDATE tokens SET revoked=0 WHERE id=?1",
                [f.destination_owner.token_id.to_string()],
            )
            .unwrap();
        f.destination
            .revoke_bridge_grant(&f.destination_owner, grant.token_id)
            .unwrap();
        assert!(matches!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope),
            Err(Error::Unauthorized)
        ));
    }
    #[test]
    fn receiver_rejects_expired_skewed_oversize_and_nil_messages_without_inbox_writes() {
        let mut f = Fixture::new();
        let grant = f.setup();
        let message = f.prepare("validation");
        let time = now().unwrap();
        for invalid in 0..6 {
            let mut e = message.envelope.clone();
            match invalid {
                0 => e.expires_at = time,
                1 => e.created_at = time + 120,
                2 => e.expires_at = e.created_at + 3601,
                3 => e.message_id = Uuid::nil(),
                4 => e.content = "€".repeat(10923),
                _ => e.content = "  ".into(),
            }
            assert!(
                matches!(
                    f.destination.receive_bridge_message(&grant.token, &e),
                    Err(Error::InvalidInput)
                ),
                "variant {invalid}"
            );
        }
        assert!(
            f.destination
                .bridge_inbox(&f.destination_owner)
                .unwrap()
                .is_empty()
        );
        f.destination
            .conn
            .execute(
                "UPDATE tokens SET expires_at=?1 WHERE id=?2",
                params![time, grant.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            f.destination
                .receive_bridge_message(&grant.token, &message.envelope),
            Err(Error::Unauthorized)
        ));
    }
    #[test]
    fn durable_claim_uncertainty_recovery_and_explicit_retry_never_auto_resend() {
        let mut f = Fixture::new();
        let _grant = f.setup();
        let message = f.prepare("attempt");
        let id = message.envelope.message_id;
        assert_eq!(f.prepare("attempt").envelope, message.envelope);
        assert!(matches!(
            f.source.prepare_bridge_message(
                &f.source_owner,
                f.source_bridge,
                "attempt",
                "Changed",
                3600
            ),
            Err(Error::Conflict)
        ));
        let send = f.source.claim_bridge_message(&f.source_owner, id).unwrap();
        assert_eq!(send.envelope, message.envelope);
        assert_eq!(send.origin, "https://destination.example");
        assert!(matches!(
            f.source.claim_bridge_message(&f.source_owner, id),
            Err(Error::Conflict)
        ));
        assert_eq!(f.source.recover_bridge_messages().unwrap(), 1);
        assert_eq!(f.source.recover_bridge_messages().unwrap(), 0);
        assert!(matches!(
            f.source.claim_bridge_message(&f.source_owner, id),
            Err(Error::Conflict)
        ));
        assert_eq!(
            f.source
                .retry_bridge_message(&f.source_owner, id)
                .unwrap()
                .state,
            "ready"
        );
        f.source.claim_bridge_message(&f.source_owner, id).unwrap();
        f.source
            .conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [f.source_owner.token_id.to_string()],
            )
            .unwrap();
        // HTTP already happened: exact previous claimant can record its result after revocation.
        f.source
            .finish_bridge_message(&f.source_owner, id, true)
            .unwrap();
        let tx = f.source.conn.unchecked_transaction().unwrap();
        let delivered = outbox(&tx, id).unwrap();
        assert_eq!(delivered.state, "delivered");
        assert_eq!(delivered.attempts, 2);
        drop(tx);
        assert!(matches!(
            f.source.claim_bridge_message(&f.source_owner, id),
            Err(Error::Unauthorized)
        ));
        assert!(f.source.verify_audit().is_ok());
    }
    #[test]
    fn manual_review_is_atomic_and_member_cannot_approve_foreign_content() {
        let mut f = Fixture::new();
        let grant = f.setup();
        let message = f.prepare("rollback");
        let id = message.envelope.message_id;
        f.destination
            .receive_bridge_message(&grant.token, &message.envelope)
            .unwrap();
        let member_token = f
            .destination
            .create_user(
                &f.destination_owner,
                "member",
                &Secret::new("member fixture password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = f.destination.authenticate(&member_token).unwrap();
        assert!(matches!(
            f.destination.review_bridge_message(&member, id, None),
            Err(Error::Forbidden)
        ));
        let room = f
            .destination
            .collaboration_rooms(&f.destination_owner)
            .unwrap()[0]
            .id;
        f.destination.conn.execute_batch("CREATE TRIGGER fail_bridge_review BEFORE INSERT ON audit WHEN NEW.action='bridge.message_reviewed' BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(matches!(
            f.destination
                .review_bridge_message(&f.destination_owner, id, Some(room)),
            Err(Error::Storage)
        ));
        assert_eq!(
            f.destination.bridge_inbox(&f.destination_owner).unwrap()[0].state,
            "pending_review"
        );
        assert!(
            f.destination
                .room_messages(&f.destination_owner, room, None, 100)
                .unwrap()
                .messages
                .is_empty()
        );
        f.destination
            .conn
            .execute_batch("DROP TRIGGER fail_bridge_review")
            .unwrap();
        assert_eq!(
            f.destination
                .review_bridge_message(&f.destination_owner, id, None)
                .unwrap()
                .state,
            "rejected"
        );
    }
    #[test]
    fn target_configuration_is_https_origin_only_and_secret_is_encrypted_and_bound() {
        let mut f = Fixture::new();
        let grant = f.setup();
        for origin in [
            "http://destination.example",
            "https://u:p@destination.example",
            "https://destination.example/path",
            "https://destination.example?key=value",
            "https://destination.example#part",
        ] {
            assert!(matches!(
                f.source.configure_bridge_target(
                    &f.source_owner,
                    f.source_bridge,
                    origin,
                    &grant.token,
                    None
                ),
                Err(Error::InvalidInput)
            ));
        }
        let encrypted: Vec<u8> = f
            .source
            .conn
            .query_row(
                "SELECT receiver_token FROM bridge_targets WHERE bridge_id=?1",
                [f.source_bridge.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !encrypted
                .windows(grant.token.expose().len())
                .any(|w| w == grant.token.expose().as_bytes())
        );
        assert!(
            f.source
                .key
                .open(&encrypted, binding(Uuid::new_v4()).as_bytes())
                .is_err()
        );
    }
    #[test]
    fn only_the_committed_claimant_can_finish_and_uncertainty_requires_manual_resolution() {
        let mut f = Fixture::new();
        let _grant = f.setup();
        let message = f.prepare("uncertain");
        let id = message.envelope.message_id;
        let other_token = f
            .source
            .create_user(
                &f.source_owner,
                "other-admin",
                &Secret::new("other admin fixture password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let other = f.source.authenticate(&other_token).unwrap();
        f.source.claim_bridge_message(&f.source_owner, id).unwrap();
        assert!(matches!(
            f.source.finish_bridge_message(&other, id, true),
            Err(Error::Conflict)
        ));
        f.source
            .finish_bridge_message(&f.source_owner, id, false)
            .unwrap();
        assert!(matches!(
            f.source.claim_bridge_message(&other, id),
            Err(Error::Conflict)
        ));
        f.source
            .set_cross_organization_bridge_enabled(&f.source_owner, f.source_bridge, false, 1)
            .unwrap();
        assert!(matches!(
            f.source.retry_bridge_message(&other, id),
            Err(Error::Forbidden)
        ));
        // Reconciliation records an already-observed remote receipt; it sends nothing.
        assert_eq!(
            f.source.reconcile_bridge_message(&other, id).unwrap().state,
            "delivered"
        );
        assert!(matches!(
            f.source.reconcile_bridge_message(&other, id),
            Err(Error::Conflict)
        ));
    }
}
