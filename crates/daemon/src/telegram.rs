//! Explicitly enabled Telegram gateway steps with durable acceptance and conservative delivery.
//!
//! The supervisor owns activation, cancellation and backoff. These functions never retry an
//! uncertain send and never turn incoming message content into server-side authority.
use botbook_channels::telegram::{PollBatch, Telegram, render};
use botbook_core::{Error, Result, Uuid};
use botbook_store::{OrgStore, Store};
use std::future::Future;

/// Transport boundary used by the production client and deterministic local tests.
pub trait TelegramTransport: Send + Sync {
    fn poll(&self, offset: i64) -> impl Future<Output = Result<PollBatch>> + Send;
    fn send(&self, chat: i64, text: &str) -> impl Future<Output = Result<i64>> + Send;
}

impl TelegramTransport for Telegram {
    async fn poll(&self, offset: i64) -> Result<PollBatch> {
        self.get_updates(offset).await
    }

    async fn send(&self, chat: i64, text: &str) -> Result<i64> {
        // A journal claim represents exactly one chunk. Never let a convenience transport call
        // partially deliver several chunks behind a single recorded outcome.
        if render(chat, text)?.len() != 1 {
            return Err(Error::InvalidInput);
        }
        let messages = self.send_message(chat, text).await?;
        match messages.as_slice() {
            [id] if *id > 0 => Ok(*id),
            _ => Err(Error::ChannelUnavailable),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub enum Language {
    #[default]
    En,
    Sl,
}

async fn database<T: Send + 'static>(
    store: Store,
    org: Uuid,
    operation: impl FnOnce(&mut OrgStore) -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(move || operation(&mut store.open(org)?))
        .await
        .map_err(|_| Error::Storage)?
}

/// Poll once, accepting the full batch durably before acknowledging its proposed offset.
/// A crash before acknowledgement can replay updates; store idempotency prevents new tasks.
pub async fn poll_once(
    store: Store,
    org: Uuid,
    channel: Uuid,
    transport: &impl TelegramTransport,
) -> Result<()> {
    // This rechecks enabled state, current role, scope, expiry and revocation before network I/O.
    let offset = database(store.clone(), org, move |db| {
        db.prepare_telegram_poll(channel)
    })
    .await?;
    let mut batch = transport.poll(offset).await?;
    if batch.received_updates > 100
        || batch.next_offset < 0
        || (batch.received_updates == 0 && batch.next_offset != offset)
        || (batch.received_updates > 0 && batch.next_offset == 0)
        || batch.messages.len() > batch.received_updates
        || batch.messages.iter().any(|message| {
            message.update_id < 0
                || message
                    .update_id
                    .checked_add(1)
                    .is_none_or(|next| next > batch.next_offset)
        })
    {
        return Err(Error::ChannelUnavailable);
    }
    batch.messages.sort_by_key(|message| message.update_id);
    database(store, org, move |db| {
        for message in batch.messages {
            // The store authenticates the immutable member/write identity and applies the
            // configured chat/user/session mapping; content is only task input data.
            db.ingest_telegram(
                channel,
                message.update_id,
                message.chat_id,
                message.sender_id,
                &message.text,
            )?;
        }
        // Includes ignored provider updates, otherwise bot/non-text updates can be polled forever.
        db.acknowledge_telegram(channel, batch.next_offset, batch.received_updates > 0)
    })
    .await
}

/// Stage completed replies and attempt at most one already-journaled chunk using English labels.
/// Returns false when idle or blocked by an unresolved uncertain delivery.
pub async fn deliver_once(
    store: Store,
    org: Uuid,
    channel: Uuid,
    transport: &impl TelegramTransport,
) -> Result<bool> {
    deliver_once_in_language(store, org, channel, transport, Language::En).await
}

/// Explicit language choice for a later channel preference surface; existing staged text is immutable.
pub async fn deliver_once_in_language(
    store: Store,
    org: Uuid,
    channel: Uuid,
    transport: &impl TelegramTransport,
    language: Language,
) -> Result<bool> {
    let claim = database(store.clone(), org, move |db| {
        // Credential lookup is deliberately gated even if no sendable reply exists.
        let runtime = db.telegram_runtime(channel)?;
        for reply in db.telegram_replies(channel)? {
            let text = match (reply.output, reply.error) {
                (_, Some(key)) => localized_error(&key, language)?,
                (Some(text), None) if !text.is_empty() => text,
                _ => localized_error("channel_unavailable", language)?,
            };
            let parts = render(runtime.config.chat_id, &text)?
                .into_iter()
                .map(|part| {
                    part.get("text")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .ok_or(Error::Storage)
                })
                .collect::<Result<Vec<_>>>()?;
            db.stage_telegram_reply(channel, reply.task_id, &parts)?;
        }
        // The journal commits inflight before the HTTP request. Cancellation afterwards must be
        // recovered as uncertain by startup recovery, never silently retried.
        db.claim_telegram_delivery(channel)
    })
    .await?;
    let Some(claim) = claim else {
        return Ok(false);
    };
    let delivery = claim.id;
    let result = transport.send(claim.chat_id, &claim.text).await;
    let result = result.and_then(|id| {
        if id > 0 {
            Ok(id)
        } else {
            Err(Error::ChannelUnavailable)
        }
    });
    match result {
        Ok(remote) => {
            database(store, org, move |db| {
                // Finalization must remain possible if the channel was disabled during issuance.
                db.finish_telegram_delivery(channel, delivery, Ok(remote))
            })
            .await?;
            Ok(true)
        }
        Err(error) => {
            let error = database(store, org, move |db| {
                db.finish_telegram_delivery(channel, delivery, Err(&error))?;
                Ok(error)
            })
            .await?;
            Err(error)
        }
    }
}

fn localized_error(key: &str, language: Language) -> Result<String> {
    const ERROR_KEYS: &[&str] = &[
        "unauthorized",
        "forbidden",
        "not_found",
        "conflict",
        "invalid_input",
        "storage_error",
        "audit_invalid",
        "driver_unavailable",
        "rate_limited",
        "channel_unavailable",
        "approval_rejected",
        "sandbox_unavailable",
        "subscription_required",
        "provider_login_required",
        "quota_exhausted",
        "service_stopping",
        "profile_busy",
    ];
    let key = if ERROR_KEYS.contains(&key) {
        key
    } else {
        "channel_unavailable"
    };
    let source = match language {
        Language::En => include_str!("../../../i18n/en.json"),
        Language::Sl => include_str!("../../../i18n/sl.json"),
    };
    let catalog: serde_json::Value = serde_json::from_str(source).map_err(|_| Error::Storage)?;
    catalog
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or(Error::Storage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_channels::IncomingMessage;
    use botbook_core::{ContextTrust, Principal, Role, Scope, Secret, TelegramSetup};
    use botbook_drivers::{AgentDriver, MockDriver};
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    const BOT: &str = "123456:ABCDEFGHIJKLMNOPQRSTUVWXYZ_123456";
    struct Fixture {
        _directory: tempfile::TempDir,
        store: Store,
        org: Uuid,
        channel: Uuid,
        session: Uuid,
        owner: Principal,
        service: Secret,
    }
    async fn fixture() -> Fixture {
        tokio::task::spawn_blocking(|| {
            let directory = tempfile::tempdir().unwrap();
            let store = Store::new(directory.path()).unwrap();
            let (org, token) = store
                .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
                .unwrap();
            let mut db = store.open(org).unwrap();
            let owner = db.authenticate(&token).unwrap();
            let session = db
                .create_session(&owner, None, "Telegram test", false)
                .unwrap();
            let service = db
                .create_user(
                    &owner,
                    "channel-service",
                    &Secret::new("service test password".into()),
                    Role::Member,
                    Scope::Write,
                )
                .unwrap();
            let channel = db
                .create_telegram(
                    &owner,
                    &TelegramSetup {
                        name: "reference",
                        session_id: session.id,
                        chat_id: 123,
                        allowed_users: &[456],
                        bot_token: &Secret::new(BOT.into()),
                        service_token: &service,
                        require_approval: false,
                    },
                )
                .unwrap();
            db.set_telegram_enabled(&owner, channel.id, true).unwrap();
            Fixture {
                _directory: directory,
                store,
                org,
                channel: channel.id,
                session: session.id,
                owner,
                service,
            }
        })
        .await
        .unwrap()
    }
    struct Fake {
        polls: AtomicUsize,
        sends: AtomicUsize,
        messages: Vec<IncomingMessage>,
        next_offset: i64,
        received_updates: usize,
        fail_send: bool,
        sent: Mutex<Vec<(i64, String)>>,
    }
    impl Fake {
        fn message(text: &str) -> Self {
            Self {
                polls: AtomicUsize::new(0),
                sends: AtomicUsize::new(0),
                messages: vec![IncomingMessage {
                    update_id: 7,
                    message_id: 9,
                    chat_id: 123,
                    sender_id: 456,
                    text: text.into(),
                    trust: ContextTrust::UntrustedData,
                }],
                next_offset: 8,
                received_updates: 1,
                fail_send: false,
                sent: Mutex::new(Vec::new()),
            }
        }
    }
    impl TelegramTransport for Fake {
        async fn poll(&self, _offset: i64) -> Result<PollBatch> {
            self.polls.fetch_add(1, Ordering::SeqCst);
            Ok(PollBatch {
                messages: self.messages.clone(),
                next_offset: self.next_offset,
                received_updates: self.received_updates,
            })
        }
        async fn send(&self, chat: i64, text: &str) -> Result<i64> {
            self.sends.fetch_add(1, Ordering::SeqCst);
            self.sent.lock().unwrap().push((chat, text.into()));
            if self.fail_send {
                Err(Error::ChannelUnavailable)
            } else {
                Ok(99)
            }
        }
    }
    async fn complete_next(fixture: &Fixture) {
        database(fixture.store.clone(), fixture.org, |db| {
            let task = db.claim()?.ok_or(Error::NotFound)?;
            let context = db.context_for_worker(task.id)?;
            let output = MockDriver.answer_with_context(&task.input, context.as_ref())?;
            db.complete(task.id, &output)
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn scoped_ingest_duplicate_and_reply_are_durable() {
        let fixture = fixture().await;
        let transport = Fake::message("hello");
        poll_once(
            fixture.store.clone(),
            fixture.org,
            fixture.channel,
            &transport,
        )
        .await
        .unwrap();
        poll_once(
            fixture.store.clone(),
            fixture.org,
            fixture.channel,
            &transport,
        )
        .await
        .unwrap();
        let owner = fixture.owner.clone();
        let session = fixture.session;
        let count = database(fixture.store.clone(), fixture.org, move |db| {
            Ok(db.messages(&owner, session, None)?.len())
        })
        .await
        .unwrap();
        assert_eq!(count, 1);
        complete_next(&fixture).await;
        assert!(
            deliver_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .unwrap()
        );
        assert!(
            !deliver_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .unwrap()
        );
        assert_eq!(transport.sends.load(Ordering::SeqCst), 1);
        assert_eq!(
            transport.sent.lock().unwrap()[0],
            (123, "mock: hello".into())
        );
        let owner = fixture.owner.clone();
        let channel = fixture.channel;
        let deliveries = database(fixture.store.clone(), fixture.org, move |db| {
            db.telegram_deliveries(&owner, channel)
        })
        .await
        .unwrap();
        assert_eq!(deliveries.len(), 1);
        assert_eq!(deliveries[0].state, "sent");
        assert_eq!(deliveries[0].remote_message_id, Some(99));
    }
    #[tokio::test]
    async fn ambiguous_send_is_not_automatically_retried() {
        let fixture = fixture().await;
        let mut transport = Fake::message("uncertain");
        transport.fail_send = true;
        poll_once(
            fixture.store.clone(),
            fixture.org,
            fixture.channel,
            &transport,
        )
        .await
        .unwrap();
        complete_next(&fixture).await;
        assert!(
            deliver_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .is_err()
        );
        assert!(
            !deliver_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .unwrap()
        );
        assert_eq!(transport.sends.load(Ordering::SeqCst), 1);
        let owner = fixture.owner.clone();
        let channel = fixture.channel;
        let deliveries = database(fixture.store.clone(), fixture.org, move |db| {
            db.telegram_deliveries(&owner, channel)
        })
        .await
        .unwrap();
        assert_eq!(deliveries[0].state, "uncertain");
        assert_eq!(deliveries[0].error.as_deref(), Some("channel_unavailable"));
    }
    #[tokio::test]
    async fn disabled_or_revoked_authority_prevents_transport_calls() {
        let fixture = fixture().await;
        let transport = Fake::message("no call");
        let owner = fixture.owner.clone();
        let channel = fixture.channel;
        database(fixture.store.clone(), fixture.org, move |db| {
            db.set_telegram_enabled(&owner, channel, false)
        })
        .await
        .unwrap();
        assert!(
            poll_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .is_err()
        );
        assert!(
            deliver_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .is_err()
        );
        let owner = fixture.owner.clone();
        let channel = fixture.channel;
        let service = fixture.service.clone();
        database(fixture.store.clone(), fixture.org, move |db| {
            db.set_telegram_enabled(&owner, channel, true)?;
            let principal = db.authenticate(&service)?;
            db.revoke_token(&owner, principal.token_id)
        })
        .await
        .unwrap();
        assert!(
            poll_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .is_err()
        );
        assert!(
            deliver_once(
                fixture.store.clone(),
                fixture.org,
                fixture.channel,
                &transport
            )
            .await
            .is_err()
        );
        assert_eq!(transport.polls.load(Ordering::SeqCst), 0);
        assert_eq!(transport.sends.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn unauthorized_sender_is_ignored_and_failed_batch_is_not_acknowledged() {
        let fixture = fixture().await;
        let mut transport = Fake::message("ignore");
        transport.messages[0].sender_id = 999;
        poll_once(
            fixture.store.clone(),
            fixture.org,
            fixture.channel,
            &transport,
        )
        .await
        .unwrap();
        let owner = fixture.owner.clone();
        let channel = fixture.channel;
        let session = fixture.session;
        let (messages, offset) = database(fixture.store.clone(), fixture.org, move |db| {
            Ok((
                db.messages(&owner, session, None)?.len(),
                db.telegram(&owner, channel)?.next_offset,
            ))
        })
        .await
        .unwrap();
        assert_eq!(messages, 0);
        assert_eq!(offset, 8);
        let mut bad = Fake::message("valid prefix");
        bad.messages[0].update_id = 10;
        bad.messages.push(IncomingMessage {
            update_id: 11,
            message_id: 12,
            chat_id: 123,
            sender_id: 456,
            text: String::new(),
            trust: ContextTrust::UntrustedData,
        });
        bad.received_updates = 2;
        bad.next_offset = 12;
        assert!(
            poll_once(fixture.store.clone(), fixture.org, fixture.channel, &bad)
                .await
                .is_err()
        );
        let owner = fixture.owner.clone();
        let channel = fixture.channel;
        assert_eq!(
            database(fixture.store.clone(), fixture.org, move |db| Ok(db
                .telegram(&owner, channel)?
                .next_offset))
            .await
            .unwrap(),
            8
        );
    }
    #[test]
    fn errors_are_localized_without_reflecting_unknown_values() {
        assert_eq!(
            localized_error("driver_unavailable", Language::En).unwrap(),
            "Agent driver unavailable"
        );
        assert_eq!(
            localized_error("driver_unavailable", Language::Sl).unwrap(),
            "Gonilnik agenta ni na voljo"
        );
        assert_eq!(
            localized_error("sensitive upstream URL", Language::En).unwrap(),
            "Channel unavailable"
        );
        // Catalog-backed keys must not collapse to the generic fallback.
        for key in ["quota_exhausted", "service_stopping", "profile_busy"] {
            assert_ne!(
                localized_error(key, Language::En).unwrap(),
                "Channel unavailable"
            );
        }
    }
    #[tokio::test]
    async fn interrupted_send_recovers_uncertain_without_automatic_resend() {
        use std::sync::Arc;
        struct PendingSend {
            started: tokio::sync::Notify,
            sends: AtomicUsize,
        }
        impl TelegramTransport for PendingSend {
            async fn poll(&self, offset: i64) -> Result<PollBatch> {
                Ok(PollBatch {
                    messages: Vec::new(),
                    next_offset: offset,
                    received_updates: 0,
                })
            }
            async fn send(&self, _chat: i64, _text: &str) -> Result<i64> {
                self.sends.fetch_add(1, Ordering::SeqCst);
                self.started.notify_one();
                std::future::pending().await
            }
        }
        let fixture = fixture().await;
        let input = Fake::message("interrupt");
        poll_once(fixture.store.clone(), fixture.org, fixture.channel, &input)
            .await
            .unwrap();
        complete_next(&fixture).await;
        let transport = Arc::new(PendingSend {
            started: tokio::sync::Notify::new(),
            sends: AtomicUsize::new(0),
        });
        let sender = transport.clone();
        let store = fixture.store.clone();
        let org = fixture.org;
        let channel = fixture.channel;
        let running =
            tokio::spawn(async move { deliver_once(store, org, channel, sender.as_ref()).await });
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            transport.started.notified(),
        )
        .await
        .unwrap();
        running.abort();
        assert!(running.await.unwrap_err().is_cancelled());
        assert_eq!(
            database(fixture.store.clone(), org, |db| db
                .recover_telegram_deliveries())
            .await
            .unwrap(),
            1
        );
        assert!(
            !deliver_once(fixture.store.clone(), org, channel, transport.as_ref())
                .await
                .unwrap()
        );
        assert_eq!(transport.sends.load(Ordering::SeqCst), 1);
    }
}
