//! Durable inbound idempotency and conservative per-chunk delivery outcomes.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    EnqueueRequest, Error, Execution, Principal, Result, TelegramDelivery, TelegramDeliveryClaim,
    TelegramReply, Uuid,
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

fn authorize_transaction(tx: &Transaction<'_>, channel: Uuid) -> Result<()> {
    let valid: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM telegram_channels c JOIN tokens t ON t.id=c.service_token_id JOIN users u ON u.id=t.user_id WHERE c.id=?1 AND c.enabled=1 AND t.revoked=0 AND t.expires_at>?2 AND u.id=c.service_user_id AND u.role='member' AND t.scope='write')",
            params![channel.to_string(), now()?],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if valid {
        Ok(())
    } else {
        Err(Error::Unauthorized)
    }
}

impl OrgStore {
    pub fn ingest_telegram(
        &mut self,
        channel: Uuid,
        update: i64,
        chat: i64,
        sender: u64,
        text: &str,
    ) -> Result<Option<Uuid>> {
        let (config, actor) = self.telegram_actor(channel)?;
        if update < 0 || text.is_empty() || text.len() > 32768 {
            return Err(Error::InvalidInput);
        }
        if config.chat_id != chat || !config.allowed_users.contains(&sender) {
            return Ok(None);
        }
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT task_id FROM telegram_inbox WHERE channel_id=?1 AND update_id=?2",
                params![channel.to_string(), update],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(existing) = existing {
            let task = self.task(&actor, uuid(existing)?)?;
            if task.input != text || task.session_id != Some(config.session_id) {
                return Err(Error::Conflict);
            }
            return Ok(Some(task.id));
        }
        // Actor identity is immutable for a channel. A crash before inbox insertion reuses this task key.
        let key = format!("tg:{channel}:{update}");
        let task = match self.enqueue_request(
            &actor,
            &EnqueueRequest {
                input: text,
                shared: false,
                approval: config.require_approval,
                key: &key,
                execution: &Execution::Agent,
                agent_id: None,
                session_id: Some(config.session_id),
                channel_id: Some(channel),
            },
        ) {
            Ok(task) => task,
            // The agent is gone or closed to the service user. Repeating the update cannot
            // succeed and would hold back every later one, so it is dropped and audited.
            // A channel which itself lost authority fails the check below instead.
            Err(Error::NotFound | Error::Forbidden) => {
                let tx = self
                    .conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(storage)?;
                authorize_transaction(&tx, channel)?;
                audit(
                    &tx,
                    &actor.user_id.to_string(),
                    "telegram.update_rejected",
                    &channel.to_string(),
                )?;
                tx.commit().map_err(storage)?;
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        authorize_transaction(&tx, channel)?;
        let added=tx.execute("INSERT INTO telegram_inbox(channel_id,update_id,task_id) VALUES (?1,?2,?3) ON CONFLICT(channel_id,update_id) DO NOTHING",params![channel.to_string(),update,task.id.to_string()]).map_err(storage)?;
        if added == 1 {
            audit(
                &tx,
                &actor.user_id.to_string(),
                "telegram.update_ingested",
                &channel.to_string(),
            )?;
        }
        tx.commit().map_err(storage)?;
        Ok(Some(task.id))
    }
    /// Call only after every update in the poll batch was durably ingested or intentionally ignored.
    pub fn acknowledge_telegram(
        &mut self,
        channel: Uuid,
        next_offset: i64,
        received_updates: bool,
    ) -> Result<()> {
        self.telegram_actor(channel)?;
        if next_offset < 0 {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        authorize_transaction(&tx, channel)?;
        let changed=tx.execute("UPDATE telegram_channels SET next_offset=MAX(next_offset,?1),last_update_at=CASE WHEN ?2 THEN ?3 ELSE last_update_at END WHERE id=?4 AND (next_offset<?1 OR ?2)",params![next_offset,received_updates,now()?,channel.to_string()]).map_err(storage)?;
        if changed == 1 {
            audit(
                &tx,
                "daemon",
                "telegram.batch_acknowledged",
                &channel.to_string(),
            )?;
        }
        tx.commit().map_err(storage)
    }
    /// Telegram IDs can become random after a week idle; reset before that while keeping durable dedup.
    pub fn prepare_telegram_poll(&mut self, channel: Uuid) -> Result<i64> {
        self.prepare_poll_at(channel, now()?)
    }
    fn prepare_poll_at(&mut self, channel: Uuid, time: i64) -> Result<i64> {
        let (config, _) = self.telegram_actor(channel)?;
        let last: i64 = self
            .conn
            .query_row(
                "SELECT last_update_at FROM telegram_channels WHERE id=?1",
                [channel.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if config.next_offset > 0 && last > 0 && time.saturating_sub(last) >= 6 * 86400 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            authorize_transaction(&tx, channel)?;
            tx.execute(
                "UPDATE telegram_channels SET next_offset=0 WHERE id=?1",
                [channel.to_string()],
            )
            .map_err(storage)?;
            audit(
                &tx,
                "daemon",
                "telegram.cursor_reset_after_idle",
                &channel.to_string(),
            )?;
            tx.commit().map_err(storage)?;
            return Ok(0);
        }
        Ok(config.next_offset)
    }
    pub fn telegram_replies(&self, channel: Uuid) -> Result<Vec<TelegramReply>> {
        self.telegram_actor(channel)?;
        let mut stmt=self.conn.prepare("SELECT t.id,t.output,t.error_key FROM telegram_inbox i JOIN tasks t ON t.id=i.task_id WHERE i.channel_id=?1 AND t.state IN ('completed','failed') AND NOT EXISTS(SELECT 1 FROM telegram_deliveries d WHERE d.channel_id=i.channel_id AND d.task_id=t.id) ORDER BY t.enqueue_seq LIMIT 20").map_err(storage)?;
        let rows = stmt
            .query_map([channel.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|row| {
            let (id, output, error) = row.map_err(storage)?;
            Ok(TelegramReply {
                task_id: uuid(id)?,
                output,
                error,
            })
        })
        .collect()
    }
    pub fn stage_telegram_reply(
        &mut self,
        channel: Uuid,
        task: Uuid,
        parts: &[String],
    ) -> Result<()> {
        self.telegram_actor(channel)?;
        if parts.is_empty()
            || parts.len() > 256
            || parts.iter().any(|text| {
                text.is_empty() || text.len() > 16384 || text.encode_utf16().count() > 4096
            })
            || parts.iter().map(String::len).sum::<usize>() > 1024 * 1024
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        authorize_transaction(&tx, channel)?;
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM telegram_inbox i JOIN tasks t ON t.id=i.task_id WHERE i.channel_id=?1 AND i.task_id=?2 AND t.state IN ('completed','failed'))",params![channel.to_string(),task.to_string()],|r|r.get(0)).map_err(storage)?;
        if !valid {
            return Err(Error::NotFound);
        }
        let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM telegram_deliveries WHERE channel_id=?1 AND task_id=?2)",params![channel.to_string(),task.to_string()],|r|r.get(0)).map_err(storage)?;
        if exists {
            let mut statement = tx.prepare("SELECT text FROM telegram_deliveries WHERE channel_id=?1 AND task_id=?2 ORDER BY part").map_err(storage)?;
            let rows = statement
                .query_map(params![channel.to_string(), task.to_string()], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(storage)?;
            let existing = rows
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?;
            return if existing == parts {
                Ok(())
            } else {
                Err(Error::Conflict)
            };
        }
        for (part, text) in parts.iter().enumerate() {
            tx.execute("INSERT INTO telegram_deliveries(id,channel_id,task_id,part,text) VALUES (?1,?2,?3,?4,?5)",params![Uuid::new_v4().to_string(),channel.to_string(),task.to_string(),part as i64,text]).map_err(storage)?;
        }
        audit(&tx, "daemon", "telegram.reply_staged", &task.to_string())?;
        tx.commit().map_err(storage)
    }
    pub fn claim_telegram_delivery(
        &mut self,
        channel: Uuid,
    ) -> Result<Option<TelegramDeliveryClaim>> {
        let (config, _) = self.telegram_actor(channel)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        authorize_transaction(&tx, channel)?;
        let blocked:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM telegram_deliveries WHERE channel_id=?1 AND state IN ('inflight','uncertain'))",[channel.to_string()],|r|r.get(0)).map_err(storage)?;
        if blocked {
            return Ok(None);
        }
        let pending:Option<(String,String)>=tx.query_row("SELECT d.id,d.text FROM telegram_deliveries d JOIN tasks t ON t.id=d.task_id WHERE d.channel_id=?1 AND d.state='pending' ORDER BY t.enqueue_seq,d.part LIMIT 1",[channel.to_string()],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(storage)?;
        let Some((id, text)) = pending else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE telegram_deliveries SET state='inflight' WHERE id=?1",
            [&id],
        )
        .map_err(storage)?;
        audit(&tx, "daemon", "telegram.delivery_started", &id)?;
        tx.commit().map_err(storage)?;
        Ok(Some(TelegramDeliveryClaim {
            id: uuid(id)?,
            chat_id: config.chat_id,
            text,
        }))
    }
    pub fn finish_telegram_delivery(
        &mut self,
        channel: Uuid,
        delivery: Uuid,
        outcome: std::result::Result<i64, &Error>,
    ) -> Result<()> {
        // Finalizing an already-issued request remains necessary even if an admin disabled/revoked meanwhile.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (state, remote, error) = match outcome {
            Ok(remote) if remote > 0 => ("sent", Some(remote), None),
            Ok(_) => return Err(Error::InvalidInput),
            // Telegram answered 429: it refused the request, so sending again cannot duplicate it.
            Err(error @ Error::RateLimited) => ("pending", None, Some(error.to_string())),
            Err(error) => ("uncertain", None, Some(error.to_string())),
        };
        if tx.execute("UPDATE telegram_deliveries SET state=?1,remote_message_id=?2,error_key=?3 WHERE id=?4 AND channel_id=?5 AND state='inflight'",params![state,remote,error,delivery.to_string(),channel.to_string()]).map_err(storage)?!=1 {return Err(Error::Conflict);}
        audit(
            &tx,
            "daemon",
            match state {
                "sent" => "telegram.delivery_sent",
                "pending" => "telegram.delivery_rate_limited",
                _ => "telegram.delivery_uncertain",
            },
            &delivery.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    /// On daemon restart, do not resend requests whose remote outcome could have been lost.
    pub fn recover_telegram_deliveries(&mut self) -> Result<usize> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let count=tx.execute("UPDATE telegram_deliveries SET state='uncertain',error_key='channel_unavailable' WHERE state='inflight'",[]).map_err(storage)?;
        if count > 0 {
            audit(
                &tx,
                "daemon",
                "telegram.delivery_recovered_uncertain",
                &count.to_string(),
            )?;
        }
        tx.commit().map_err(storage)?;
        Ok(count)
    }
    /// Call only after that channel's workers have conclusively stopped and finalized their requests.
    pub fn recover_telegram_channel(&mut self, channel: Uuid) -> Result<usize> {
        self.read_telegram(channel)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let count = tx.execute("UPDATE telegram_deliveries SET state='uncertain',error_key='channel_unavailable' WHERE channel_id=?1 AND state='inflight'", [channel.to_string()]).map_err(storage)?;
        if count > 0 {
            audit(
                &tx,
                "daemon",
                "telegram.channel_deliveries_recovered_uncertain",
                &channel.to_string(),
            )?;
        }
        tx.commit().map_err(storage)?;
        Ok(count)
    }
    pub fn telegram_deliveries(
        &self,
        actor: &Principal,
        channel: Uuid,
    ) -> Result<Vec<TelegramDelivery>> {
        actor.admin()?;
        self.read_telegram(channel)?;
        let mut stmt=self.conn.prepare("SELECT id,task_id,part,state,remote_message_id,error_key FROM telegram_deliveries WHERE channel_id=?1 ORDER BY state IN ('inflight','uncertain') DESC, rowid DESC LIMIT 100").map_err(storage)?;
        let rows = stmt
            .query_map([channel.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|row| {
            let (id, task, part, state, remote_message_id, error) = row.map_err(storage)?;
            Ok(TelegramDelivery {
                id: uuid(id)?,
                task_id: uuid(task)?,
                part,
                state,
                remote_message_id,
                error,
            })
        })
        .collect()
    }
    /// delivered=false is an explicit admin retry decision and may duplicate a remotely accepted message.
    pub fn resolve_telegram_delivery(
        &mut self,
        actor: &Principal,
        channel: Uuid,
        delivery: Uuid,
        delivered: bool,
    ) -> Result<()> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        if tx.execute("UPDATE telegram_deliveries SET state=?1,error_key=NULL WHERE id=?2 AND channel_id=?3 AND state='uncertain'",params![if delivered{"sent"}else{"pending"},delivery.to_string(),channel.to_string()]).map_err(storage)?!=1 {return Err(Error::Conflict);}
        audit(
            &tx,
            &actor.user_id.to_string(),
            if delivered {
                "telegram.delivery_resolved_sent"
            } else {
                "telegram.delivery_retry_authorized"
            },
            &delivery.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    pub fn record_telegram_error(&mut self, channel: Uuid, error: Option<&Error>) -> Result<()> {
        let key = error.map(ToString::to_string);
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let changed = tx
            .execute(
                "UPDATE telegram_channels SET last_error=?1 WHERE id=?2 AND last_error IS NOT ?1",
                params![key, channel.to_string()],
            )
            .map_err(storage)?;
        if changed > 0 {
            audit(
                &tx,
                "daemon",
                "telegram.status_changed",
                &channel.to_string(),
            )?;
        }
        tx.commit().map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{Role, Scope, Secret, TelegramSetup};

    struct Fixture {
        _directory: tempfile::TempDir,
        store: Store,
        organization: Uuid,
        owner: Principal,
        service: Secret,
        channel: Uuid,
        session: Uuid,
    }

    impl Fixture {
        fn new() -> Self {
            let (directory, store, organization, owner_token) = crate::tests::fixture();
            let mut db = store.open(organization).unwrap();
            let owner = db.authenticate(&owner_token).unwrap();
            let session = db
                .create_session(&owner, None, "Delivery fixture", false)
                .unwrap();
            let service = db
                .create_user(
                    &owner,
                    "delivery-service",
                    &Secret::new("synthetic service password".into()),
                    Role::Member,
                    Scope::Write,
                )
                .unwrap();
            let config = db
                .create_telegram(
                    &owner,
                    &TelegramSetup {
                        name: "delivery-fixture",
                        session_id: session.id,
                        chat_id: 123,
                        allowed_users: &[456],
                        bot_token: &Secret::new("123456:ABCDEFGHIJKLMNOPQRSTUVWXYZ_123456".into()),
                        service_token: &service,
                        require_approval: false,
                    },
                )
                .unwrap();
            db.set_telegram_enabled(&owner, config.id, true).unwrap();
            Self {
                _directory: directory,
                store,
                organization,
                owner,
                service,
                channel: config.id,
                session: session.id,
            }
        }

        fn db(&self) -> OrgStore {
            self.store.open(self.organization).unwrap()
        }

        fn completed_task(&self, db: &mut OrgStore, update: i64) -> Uuid {
            let task = db
                .ingest_telegram(self.channel, update, 123, 456, "synthetic input")
                .unwrap()
                .unwrap();
            assert_eq!(db.claim().unwrap().unwrap().id, task);
            db.complete(task, "synthetic output").unwrap();
            task
        }
    }

    #[test]
    fn ingest_checks_sender_and_preserves_idempotency_across_restart() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        assert!(
            db.ingest_telegram(fixture.channel, 11, 999, 456, "ignored")
                .unwrap()
                .is_none()
        );
        assert!(
            db.ingest_telegram(fixture.channel, 11, 123, 999, "ignored")
                .unwrap()
                .is_none()
        );
        assert_eq!(
            db.messages(&fixture.owner, fixture.session, None)
                .unwrap()
                .len(),
            0
        );
        let task = db
            .ingest_telegram(fixture.channel, 11, 123, 456, "original")
            .unwrap()
            .unwrap();
        assert_eq!(
            db.ingest_telegram(fixture.channel, 11, 123, 456, "original")
                .unwrap(),
            Some(task)
        );
        assert!(matches!(
            db.ingest_telegram(fixture.channel, 11, 123, 456, "changed"),
            Err(Error::Conflict)
        ));
        assert_eq!(db.prepare_telegram_poll(fixture.channel).unwrap(), 0);
        assert_eq!(
            db.messages(&fixture.owner, fixture.session, None)
                .unwrap()
                .len(),
            1
        );
        db.acknowledge_telegram(fixture.channel, 12, true).unwrap();
        drop(db);
        let mut db = fixture.db();
        assert_eq!(
            db.ingest_telegram(fixture.channel, 11, 123, 456, "original")
                .unwrap(),
            Some(task)
        );
        db.acknowledge_telegram(fixture.channel, 5, false).unwrap();
        assert_eq!(db.prepare_telegram_poll(fixture.channel).unwrap(), 12);
        assert!(db.acknowledge_telegram(fixture.channel, -1, false).is_err());
        assert_eq!(
            db.conn
                .query_row("SELECT count(*) FROM telegram_inbox", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn update_for_a_removed_agent_is_rejected_without_holding_the_batch() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        db.conn
            .execute(
                "INSERT INTO removed_agents(agent_id,removed_at,removed_by) SELECT agent_id,0,'test' FROM sessions WHERE id=?1",
                [fixture.session.to_string()],
            )
            .unwrap();
        assert_eq!(
            db.ingest_telegram(fixture.channel, 11, 123, 456, "nobody home")
                .unwrap(),
            None
        );
        db.acknowledge_telegram(fixture.channel, 12, true).unwrap();
        assert_eq!(db.prepare_telegram_poll(fixture.channel).unwrap(), 12);
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn crash_between_enqueue_and_inbox_insert_reuses_task_even_after_token_rotation() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let service = db.authenticate(&fixture.service).unwrap();
        let key = format!("tg:{}:22", fixture.channel);
        let task = db
            .enqueue_request(
                &service,
                &EnqueueRequest {
                    input: "crash gap",
                    shared: false,
                    approval: false,
                    key: &key,
                    execution: &Execution::Agent,
                    agent_id: None,
                    session_id: Some(fixture.session),
                    channel_id: Some(fixture.channel),
                },
            )
            .unwrap();
        assert_eq!(
            db.conn
                .query_row("SELECT count(*) FROM telegram_inbox", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let rotated = db.rotate_token(&service).unwrap();
        db.rotate_telegram_service_token(&fixture.owner, fixture.channel, &rotated.token)
            .unwrap();
        drop(db);
        let mut db = fixture.db();
        assert_eq!(
            db.ingest_telegram(fixture.channel, 22, 123, 456, "crash gap")
                .unwrap(),
            Some(task.id)
        );
        assert_eq!(
            db.messages(&fixture.owner, fixture.session, None)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            db.conn
                .query_row("SELECT count(*) FROM telegram_inbox", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let current = db.authenticate(&rotated.token).unwrap();
        db.revoke_token(&fixture.owner, current.token_id).unwrap();
        assert!(matches!(
            db.ingest_telegram(fixture.channel, 23, 123, 456, "revoked"),
            Err(Error::Unauthorized)
        ));
        assert!(db.claim_telegram_delivery(fixture.channel).is_err());
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn chunks_are_immutable_and_uncertainty_requires_explicit_admin_resolution() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 30);
        let replies = db.telegram_replies(fixture.channel).unwrap();
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].output.as_deref(), Some("synthetic output"));
        let parts = vec!["first part".to_owned(), "second part".to_owned()];
        db.stage_telegram_reply(fixture.channel, task, &parts)
            .unwrap();
        db.stage_telegram_reply(fixture.channel, task, &parts)
            .unwrap();
        assert!(matches!(
            db.stage_telegram_reply(fixture.channel, task, &["different".into()]),
            Err(Error::Conflict)
        ));
        assert!(db.telegram_replies(fixture.channel).unwrap().is_empty());
        let first = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        assert_eq!(first.text, "first part");
        assert!(
            db.claim_telegram_delivery(fixture.channel)
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            db.resolve_telegram_delivery(&fixture.owner, fixture.channel, first.id, false),
            Err(Error::Conflict)
        ));
        db.finish_telegram_delivery(fixture.channel, first.id, Err(&Error::ChannelUnavailable))
            .unwrap();
        assert!(
            db.claim_telegram_delivery(fixture.channel)
                .unwrap()
                .is_none()
        );
        let service = db.authenticate(&fixture.service).unwrap();
        assert!(db.telegram_deliveries(&service, fixture.channel).is_err());
        assert!(matches!(
            db.resolve_telegram_delivery(&service, fixture.channel, first.id, true),
            Err(Error::Forbidden)
        ));
        db.resolve_telegram_delivery(&fixture.owner, fixture.channel, first.id, true)
            .unwrap();
        let second = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        assert_eq!(second.text, "second part");
        db.finish_telegram_delivery(fixture.channel, second.id, Ok(101))
            .unwrap();
        assert!(
            db.claim_telegram_delivery(fixture.channel)
                .unwrap()
                .is_none()
        );
        let deliveries = db
            .telegram_deliveries(&fixture.owner, fixture.channel)
            .unwrap();
        assert_eq!(deliveries.len(), 2);
        assert!(deliveries.iter().all(|delivery| delivery.state == "sent"));
        assert_eq!(
            deliveries
                .iter()
                .find(|delivery| delivery.id == first.id)
                .unwrap()
                .remote_message_id,
            None
        );
        assert_eq!(
            deliveries
                .iter()
                .find(|delivery| delivery.id == second.id)
                .unwrap()
                .remote_message_id,
            Some(101)
        );
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn rate_limited_delivery_stays_pending_and_is_claimed_again() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 35);
        db.stage_telegram_reply(fixture.channel, task, &["one part".into()])
            .unwrap();
        let first = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        db.finish_telegram_delivery(fixture.channel, first.id, Err(&Error::RateLimited))
            .unwrap();
        assert_eq!(db.recover_telegram_channel(fixture.channel).unwrap(), 0);
        let retried = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        assert_eq!(retried.id, first.id);
        db.finish_telegram_delivery(fixture.channel, retried.id, Ok(303))
            .unwrap();
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn blocking_uncertain_delivery_stays_listed_behind_many_newer_ones() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 36);
        db.stage_telegram_reply(fixture.channel, task, &vec!["part".to_owned(); 102])
            .unwrap();
        let first = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        db.finish_telegram_delivery(fixture.channel, first.id, Err(&Error::ChannelUnavailable))
            .unwrap();
        let listed = db
            .telegram_deliveries(&fixture.owner, fixture.channel)
            .unwrap();
        assert_eq!(listed.len(), 100);
        assert_eq!(listed[0].id, first.id);
    }

    #[test]
    fn restart_recovers_inflight_to_uncertain_without_automatic_retry() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 40);
        db.stage_telegram_reply(fixture.channel, task, &["one part".into()])
            .unwrap();
        let first = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        drop(db);
        let mut db = fixture.db();
        assert_eq!(db.recover_telegram_deliveries().unwrap(), 1);
        assert_eq!(db.recover_telegram_deliveries().unwrap(), 0);
        assert_eq!(
            db.telegram_deliveries(&fixture.owner, fixture.channel)
                .unwrap()[0]
                .state,
            "uncertain"
        );
        assert!(
            db.claim_telegram_delivery(fixture.channel)
                .unwrap()
                .is_none()
        );
        db.resolve_telegram_delivery(&fixture.owner, fixture.channel, first.id, false)
            .unwrap();
        let retried = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        assert_eq!(retried.id, first.id);
        assert_eq!(retried.text, "one part");
        db.finish_telegram_delivery(fixture.channel, retried.id, Ok(202))
            .unwrap();
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn concurrent_claims_issue_only_one_chunk() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 50);
        db.stage_telegram_reply(fixture.channel, task, &["one".into(), "two".into()])
            .unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut jobs = Vec::new();
        for _ in 0..2 {
            let store = fixture.store.clone();
            let ready = barrier.clone();
            let organization = fixture.organization;
            let channel = fixture.channel;
            jobs.push(std::thread::spawn(move || {
                let mut db = store.open(organization).unwrap();
                ready.wait();
                db.claim_telegram_delivery(channel).unwrap().is_some()
            }));
        }
        assert_eq!(
            jobs.into_iter()
                .filter_map(|job| job.join().ok())
                .filter(|claimed| *claimed)
                .count(),
            1
        );
        assert_eq!(db.recover_telegram_deliveries().unwrap(), 1);
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn idle_cursor_reset_retains_dedup_and_status_updates_do_not_spam_audit() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let original = db
            .ingest_telegram(fixture.channel, 90, 123, 456, "before idle")
            .unwrap()
            .unwrap();
        db.acknowledge_telegram(fixture.channel, 91, true).unwrap();
        let last = db
            .conn
            .query_row(
                "SELECT last_update_at FROM telegram_channels WHERE id=?1",
                [fixture.channel.to_string()],
                |row| row.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(
            db.prepare_poll_at(fixture.channel, last + 6 * 86400 - 1)
                .unwrap(),
            91
        );
        assert_eq!(
            db.prepare_poll_at(fixture.channel, last + 6 * 86400)
                .unwrap(),
            0
        );
        assert_eq!(
            db.ingest_telegram(fixture.channel, 90, 123, 456, "before idle")
                .unwrap(),
            Some(original)
        );
        db.acknowledge_telegram(fixture.channel, 5, true).unwrap();
        assert_eq!(db.prepare_telegram_poll(fixture.channel).unwrap(), 5);
        let count = db.verify_audit().unwrap();
        db.acknowledge_telegram(fixture.channel, 5, false).unwrap();
        assert_eq!(db.verify_audit().unwrap(), count);
        db.record_telegram_error(fixture.channel, Some(&Error::RateLimited))
            .unwrap();
        let once = db.verify_audit().unwrap();
        db.record_telegram_error(fixture.channel, Some(&Error::RateLimited))
            .unwrap();
        assert_eq!(db.verify_audit().unwrap(), once);
        db.record_telegram_error(fixture.channel, None).unwrap();
        assert!(
            db.read_telegram(fixture.channel)
                .unwrap()
                .last_error
                .is_none()
        );
        assert_eq!(
            db.messages(&fixture.owner, fixture.session, None)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn disabled_or_escalated_service_identity_cannot_stage_or_claim() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 60);
        db.stage_telegram_reply(fixture.channel, task, &["one".into()])
            .unwrap();
        let service = db.authenticate(&fixture.service).unwrap();
        db.conn
            .execute(
                "UPDATE users SET role='admin' WHERE id=?1",
                [service.user_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.claim_telegram_delivery(fixture.channel),
            Err(Error::Forbidden)
        ));
        db.conn
            .execute(
                "UPDATE users SET role='member' WHERE id=?1",
                [service.user_id.to_string()],
            )
            .unwrap();
        db.set_telegram_enabled(&fixture.owner, fixture.channel, false)
            .unwrap();
        assert!(matches!(
            db.claim_telegram_delivery(fixture.channel),
            Err(Error::ChannelUnavailable)
        ));
        assert!(
            db.stage_telegram_reply(fixture.channel, task, &["one".into()])
                .is_err()
        );
        assert!(db.acknowledge_telegram(fixture.channel, 61, true).is_err());
        assert!(db.prepare_telegram_poll(fixture.channel).is_err());
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn committed_disable_or_revoke_is_rechecked_after_waiting_for_claim_transaction() {
        for revoke in [false, true] {
            let fixture = Fixture::new();
            let mut writer = fixture.db();
            let task = fixture.completed_task(&mut writer, 70);
            writer
                .stage_telegram_reply(fixture.channel, task, &["one".into()])
                .unwrap();
            let service = writer.authenticate(&fixture.service).unwrap();
            let mut claimant = fixture.db();
            let (waiting, blocked) = std::sync::mpsc::sync_channel(1);
            claimant
                .conn
                .busy_handler(Some(move |attempt| {
                    if attempt == 0 {
                        let _ = waiting.try_send(());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    attempt < 5000
                }))
                .unwrap();
            let transaction = writer
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            if revoke {
                transaction
                    .execute(
                        "UPDATE tokens SET revoked=1 WHERE id=?1",
                        [service.token_id.to_string()],
                    )
                    .unwrap();
            } else {
                transaction
                    .execute(
                        "UPDATE telegram_channels SET enabled=0 WHERE id=?1",
                        [fixture.channel.to_string()],
                    )
                    .unwrap();
            }
            let channel = fixture.channel;
            let job = std::thread::spawn(move || claimant.claim_telegram_delivery(channel));
            // WAL readers see the old authorized snapshot; the callback proves the claimant reached
            // BEGIN IMMEDIATE and is waiting behind our still-uncommitted disable/revoke.
            blocked
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            transaction.commit().unwrap();
            assert!(matches!(job.join().unwrap(), Err(Error::Unauthorized)));
            assert_eq!(
                writer
                    .conn
                    .query_row(
                        "SELECT count(*) FROM telegram_deliveries WHERE state='inflight'",
                        [],
                        |row| row.get::<_, i64>(0)
                    )
                    .unwrap(),
                0
            );
        }
    }

    #[test]
    fn per_channel_recovery_does_not_touch_another_channels_live_request() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let first_task = fixture.completed_task(&mut db, 80);
        db.stage_telegram_reply(fixture.channel, first_task, &["first channel".into()])
            .unwrap();
        db.claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        let second = db
            .create_telegram(
                &fixture.owner,
                &TelegramSetup {
                    name: "second-delivery-fixture",
                    session_id: fixture.session,
                    chat_id: 321,
                    allowed_users: &[654],
                    bot_token: &Secret::new("234567:ABCDEFGHIJKLMNOPQRSTUVWXYZ_123456".into()),
                    service_token: &fixture.service,
                    require_approval: false,
                },
            )
            .unwrap();
        db.set_telegram_enabled(&fixture.owner, second.id, true)
            .unwrap();
        let second_task = db
            .ingest_telegram(second.id, 80, 321, 654, "second input")
            .unwrap()
            .unwrap();
        assert_eq!(db.claim().unwrap().unwrap().id, second_task);
        db.complete(second_task, "second output").unwrap();
        db.stage_telegram_reply(second.id, second_task, &["second channel".into()])
            .unwrap();
        let second_claim = db.claim_telegram_delivery(second.id).unwrap().unwrap();
        assert_eq!(db.recover_telegram_channel(fixture.channel).unwrap(), 1);
        assert_eq!(
            db.telegram_deliveries(&fixture.owner, fixture.channel)
                .unwrap()[0]
                .state,
            "uncertain"
        );
        assert_eq!(
            db.telegram_deliveries(&fixture.owner, second.id).unwrap()[0].state,
            "inflight"
        );
        db.finish_telegram_delivery(second.id, second_claim.id, Ok(303))
            .unwrap();
        assert_eq!(db.recover_telegram_deliveries().unwrap(), 0);
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn revoked_administrator_cannot_resolve_uncertainty_with_a_stale_principal() {
        let fixture = Fixture::new();
        let mut db = fixture.db();
        let task = fixture.completed_task(&mut db, 90);
        db.stage_telegram_reply(fixture.channel, task, &["one".into()])
            .unwrap();
        let claim = db
            .claim_telegram_delivery(fixture.channel)
            .unwrap()
            .unwrap();
        db.finish_telegram_delivery(fixture.channel, claim.id, Err(&Error::ChannelUnavailable))
            .unwrap();
        db.revoke_token(&fixture.owner, fixture.owner.token_id)
            .unwrap();
        assert!(matches!(
            db.resolve_telegram_delivery(&fixture.owner, fixture.channel, claim.id, false),
            Err(Error::Unauthorized)
        ));
        assert_eq!(
            db.conn
                .query_row(
                    "SELECT state FROM telegram_deliveries WHERE id=?1",
                    [claim.id.to_string()],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "uncertain"
        );
        assert!(db.verify_audit().is_ok());
    }
}
