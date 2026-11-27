//! Disabled mailbox rule metadata and encrypted credentials; this module does not connect to mail servers.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, MailCredentialRotation, MailCursorReset, MailReceiptInput, MailReceiptOutcome,
    MailReceiptReason, MailReceiptReservationInput, MailReceiptReservationStatus, MailRuleCreate,
    MailRuleView, MailTransport, Principal, Result, Secret, Uuid,
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

const MAX_MAIL_RULES: i64 = 16;
const MAX_MAIL_PARSE_BYTES: u32 = 1_048_576;
const MAX_MAIL_HASH_BYTES: u32 = 8_388_608;

type MailUidResetRow = (String, u16, String, String, bool, u32, Option<u32>, u32);
type MailReceiptBindingRow = (bool, u32, Option<u32>, u32, String, String, String, bool);
type MailReceiptReplayRow = (Vec<u8>, u32, String, String, Option<String>, Option<String>);
type MailReceiptReservationRow = (u32, u32, Vec<u8>, u32, u32, Option<u32>, u32);
#[cfg(test)]
type MailReceiptTestRow = (u32, Vec<u8>, u32, String, String, Option<String>);

/// Encrypted mailbox credential envelope; deliberately has no Debug or serialization impl.
struct MailCredentialCiphertext(Vec<u8>);

impl MailCredentialCiphertext {
    fn seal(
        key: &botbook_auth::crypto::VaultKey,
        secret: &Secret,
        org: Uuid,
        rule: Uuid,
        revision: u32,
    ) -> Result<Self> {
        Ok(Self(
            key.seal(secret, binding(org, rule, revision).as_bytes())?,
        ))
    }

    fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailReceiptWrite {
    Recorded,
    Replayed,
}

fn binding(org: Uuid, rule: Uuid, revision: u32) -> String {
    format!("botbook/mail-credential/v1/{org}/{rule}/{revision}")
}

fn validate_config(host: &str, mailbox: &str, username: &str, credential: &Secret) -> Result<()> {
    if !valid_hostname(host)
        || mailbox.trim().is_empty()
        || mailbox.len() > 255
        || mailbox.chars().any(char::is_control)
        || username.trim().is_empty()
        || username.len() > 254
        || username.chars().any(char::is_control)
        || validate_credential(credential).is_err()
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn validate_credential(credential: &Secret) -> Result<()> {
    if credential.expose().is_empty()
        || credential.expose().len() > 512
        || credential.expose().chars().any(char::is_control)
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn validate_source_confirmation(host: &str, mailbox: &str, username: &str) -> Result<()> {
    if !valid_hostname(host)
        || mailbox.trim().is_empty()
        || mailbox.len() > 255
        || mailbox.chars().any(char::is_control)
        || username.trim().is_empty()
        || username.len() > 254
        || username.chars().any(char::is_control)
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn valid_hostname(host: &str) -> bool {
    if host.is_empty()
        || host.len() > 253
        || !host.is_ascii()
        || host.ends_with('.')
        || host.split('.').count() < 2
        || !host.bytes().any(|byte| byte.is_ascii_alphabetic())
    {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.as_bytes()[0].is_ascii_alphanumeric()
            && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

fn view(tx: &Transaction<'_>, id: Uuid) -> Result<MailRuleView> {
    let row = tx
        .query_row(
            "SELECT host,port,transport,mailbox,room_id,agent_id,enabled,credential_ciphertext IS NOT NULL,uidvalidity,last_uid,revision,created_at,updated_at FROM mailbox_rules WHERE id=?1",
            [id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u16>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, bool>(6)?,
                    row.get::<_, bool>(7)?,
                    row.get::<_, Option<u32>>(8)?,
                    row.get::<_, u32>(9)?,
                    row.get::<_, u32>(10)?,
                    row.get::<_, i64>(11)?,
                    row.get::<_, i64>(12)?,
                ))
            },
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    let transport = match row.2.as_str() {
        "start_tls" => MailTransport::StartTls,
        "implicit_tls" => MailTransport::ImplicitTls,
        _ => return Err(Error::Storage),
    };
    Ok(MailRuleView {
        id,
        host: row.0,
        port: row.1,
        transport,
        mailbox: row.3,
        room_id: uuid(row.4)?,
        agent_id: uuid(row.5)?,
        enabled: row.6,
        credential_configured: row.7,
        cursor_uidvalidity: row.8,
        cursor_uid: row.9,
        revision: row.10,
        created_at: row.11,
        updated_at: row.12,
    })
}

fn organization_id(tx: &Transaction<'_>) -> Result<Uuid> {
    tx.query_row("SELECT id FROM organization LIMIT 1", [], |row| {
        row.get::<_, String>(0)
    })
    .map_err(storage)
    .and_then(uuid)
}

impl OrgStore {
    /// Persist a hash-only in-flight UID checkpoint before parsing. It does not advance the
    /// mailbox cursor. Retrying the same UID/digest resumes the reservation; a competing UID or
    /// changed digest conflicts until the reservation is finalized, disabled, or reset.
    pub fn reserve_mail_receipt(
        &mut self,
        reservation: &MailReceiptReservationInput,
    ) -> Result<MailReceiptReservationStatus> {
        if reservation.expected_revision == 0
            || reservation.uidvalidity == 0
            || reservation.uid == 0
            || reservation.raw_size_bytes > MAX_MAIL_HASH_BYTES
            || reservation.expected_uidvalidity == Some(0)
        {
            return Err(Error::InvalidInput);
        }
        let rule_id = reservation.rule_id;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let row: Option<MailReceiptBindingRow> = tx
            .query_row(
                "SELECT enabled,revision,uidvalidity,last_uid,authorization_token_id,room_id,agent_id,credential_ciphertext IS NOT NULL FROM mailbox_rules WHERE id=?1",
                [rule_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((
            enabled,
            revision,
            cursor_epoch,
            cursor_uid,
            token,
            room_id,
            agent_id,
            has_credential,
        )) = row
        else {
            return Err(Error::NotFound);
        };
        if revision != reservation.expected_revision {
            return Err(Error::Conflict);
        }
        if !enabled || !has_credential {
            return Err(Error::Forbidden);
        }
        let actor =
            super::collaboration::token_actor(&tx, uuid(token)?)?.ok_or(Error::Unauthorized)?;
        actor.admin()?;
        validate_actor(&tx, &actor)?;
        let room = uuid(room_id)?;
        super::collaboration::human_room(&tx, &actor, room)?;
        let bound_agent_id = uuid(agent_id)?;
        if !super::collaboration::member_agent(&tx, room, bound_agent_id)? {
            return Err(Error::Forbidden);
        }

        let committed: Option<(Vec<u8>, u32)> = tx
            .query_row(
                "SELECT body_sha256,message_size_bytes FROM mailbox_rule_receipts WHERE rule_id=?1 AND uidvalidity=?2 AND uid=?3",
                params![rule_id.to_string(), reservation.uidvalidity, reservation.uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((digest, size)) = committed {
            if digest.as_slice() == reservation.raw_sha256.as_slice()
                && size == reservation.raw_size_bytes
                && cursor_epoch == Some(reservation.uidvalidity)
                && cursor_uid >= reservation.uid
            {
                tx.commit().map_err(storage)?;
                return Ok(MailReceiptReservationStatus::AlreadyCommitted);
            }
            return Err(Error::Conflict);
        }

        if reservation.uid <= reservation.expected_cursor_uid {
            return Err(Error::InvalidInput);
        }

        if cursor_epoch != reservation.expected_uidvalidity
            || cursor_uid != reservation.expected_cursor_uid
        {
            return Err(Error::Conflict);
        }
        if cursor_epoch.is_some_and(|epoch| epoch != reservation.uidvalidity) {
            return Err(Error::Conflict);
        }
        if cursor_epoch.is_none() {
            let epoch_used: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM mailbox_rule_uidvalidity_history WHERE rule_id=?1 AND uidvalidity=?2)",
                    params![rule_id.to_string(), reservation.uidvalidity],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if epoch_used {
                return Err(Error::Conflict);
            }
        }

        let existing: Option<MailReceiptReservationRow> = tx
            .query_row(
                "SELECT uidvalidity,uid,body_sha256,message_size_bytes,expected_revision,expected_uidvalidity,expected_cursor_uid FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
                [rule_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((epoch, uid, digest, size, old_revision, old_epoch, old_cursor)) = existing {
            if epoch == reservation.uidvalidity
                && uid == reservation.uid
                && digest.as_slice() == reservation.raw_sha256.as_slice()
                && size == reservation.raw_size_bytes
                && old_revision == reservation.expected_revision
                && old_epoch == reservation.expected_uidvalidity
                && old_cursor == reservation.expected_cursor_uid
            {
                tx.commit().map_err(storage)?;
                return Ok(MailReceiptReservationStatus::Resumed);
            }
            return Err(Error::Conflict);
        }

        tx.execute(
            "INSERT INTO mailbox_rule_receipt_reservations(rule_id,uidvalidity,uid,body_sha256,message_size_bytes,expected_revision,expected_uidvalidity,expected_cursor_uid,reserved_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![rule_id.to_string(), reservation.uidvalidity, reservation.uid, reservation.raw_sha256.as_slice(), reservation.raw_size_bytes, reservation.expected_revision, reservation.expected_uidvalidity, reservation.expected_cursor_uid, now()?],
        )
        .map_err(storage)?;
        audit(
            &tx,
            "mail-poller",
            "mail.receipt_reserved",
            &format!("{rule_id}/{}/{}", reservation.uidvalidity, reservation.uid),
        )?;
        tx.commit().map_err(storage)?;
        Ok(MailReceiptReservationStatus::Reserved)
    }

    pub fn create_mail_rule(
        &mut self,
        actor: &Principal,
        config: &MailRuleCreate<'_>,
    ) -> Result<MailRuleView> {
        actor.admin()?;
        validate_config(
            config.host,
            config.mailbox,
            config.username,
            config.credential,
        )?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        super::collaboration::human_room(&tx, actor, config.room_id)?;
        if !super::collaboration::member_agent(&tx, config.room_id, config.agent_id)? {
            return Err(Error::Forbidden);
        }
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                [config.agent_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let count: i64 = tx
            .query_row("SELECT COUNT(*) FROM mailbox_rules", [], |row| row.get(0))
            .map_err(storage)?;
        if count >= MAX_MAIL_RULES {
            return Err(Error::QuotaExhausted);
        }
        let normalized_host = config.host.to_ascii_lowercase();
        let duplicate: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM mailbox_rules WHERE host=?1 AND port=?2 AND mailbox=?3 AND username=?4)",
                params![normalized_host, config.transport.port(), config.mailbox, config.username],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if duplicate {
            return Err(Error::Conflict);
        }
        let id = Uuid::new_v4();
        let timestamp = now()?;
        let credential_ciphertext = MailCredentialCiphertext::seal(
            &self.key,
            config.credential,
            organization_id(&tx)?,
            id,
            1,
        )?;
        tx.execute(
            "INSERT INTO mailbox_rules(id,host,port,transport,mailbox,username,credential_ciphertext,room_id,agent_id,authorization_token_id,created_by,enabled,revision,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,0,1,?12,?12)",
            params![
                id.to_string(), normalized_host, config.transport.port(), config.transport.key(), config.mailbox, config.username,
                credential_ciphertext.into_bytes(), config.room_id.to_string(), config.agent_id.to_string(),
                actor.token_id.to_string(), actor.user_id.to_string(), timestamp
            ],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mail.rule_created_disabled",
            &id.to_string(),
        )?;
        let result = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn mail_rules(&self, actor: &Principal) -> Result<Vec<MailRuleView>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let mut statement = tx
            .prepare("SELECT id FROM mailbox_rules ORDER BY created_at,id")
            .map_err(storage)?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        drop(statement);
        let result = ids
            .into_iter()
            .map(|id| view(&tx, uuid(id)?))
            .collect::<Result<Vec<_>>>()?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn mail_rule(&self, actor: &Principal, id: Uuid) -> Result<MailRuleView> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let result = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn disable_mail_rule(
        &mut self,
        actor: &Principal,
        id: Uuid,
        expected_revision: u32,
    ) -> Result<MailRuleView> {
        actor.admin()?;
        if expected_revision == 0 {
            return Err(Error::InvalidInput);
        }
        let next_revision = expected_revision
            .checked_add(1)
            .ok_or(Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let changed = tx
            .execute(
                "UPDATE mailbox_rules SET credential_ciphertext=NULL,enabled=0,revision=?1,updated_at=?2 WHERE id=?3 AND revision=?4 AND credential_ciphertext IS NOT NULL",
                params![next_revision, now()?, id.to_string(), expected_revision],
            )
            .map_err(storage)?;
        if changed == 0 {
            let current: Option<u32> = tx
                .query_row(
                    "SELECT revision FROM mailbox_rules WHERE id=?1",
                    [id.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage)?;
            return if current.is_some() {
                Err(Error::Conflict)
            } else {
                Err(Error::NotFound)
            };
        }
        tx.execute(
            "DELETE FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mail.rule_credential_revoked",
            &id.to_string(),
        )?;
        let result = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    /// Replace a mailbox credential using the existing VaultKey envelope and revision AAD.
    /// Rotation always leaves the rule disabled so a future worker requires explicit activation.
    pub fn rotate_mail_rule_credential(
        &mut self,
        actor: &Principal,
        id: Uuid,
        rotation: &MailCredentialRotation<'_>,
    ) -> Result<MailRuleView> {
        actor.admin()?;
        validate_credential(rotation.credential)?;
        if rotation.expected_revision == 0 {
            return Err(Error::InvalidInput);
        }
        let next_revision = rotation
            .expected_revision
            .checked_add(1)
            .filter(|revision| *revision <= i32::MAX as u32)
            .ok_or(Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let current_revision: Option<u32> = tx
            .query_row(
                "SELECT revision FROM mailbox_rules WHERE id=?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        let Some(current_revision) = current_revision else {
            return Err(Error::NotFound);
        };
        if current_revision != rotation.expected_revision {
            return Err(Error::Conflict);
        }
        let org = organization_id(&tx)?;
        let credential_ciphertext =
            MailCredentialCiphertext::seal(&self.key, rotation.credential, org, id, next_revision)?;
        let changed = tx
            .execute(
                "UPDATE mailbox_rules SET credential_ciphertext=?1,enabled=0,revision=?2,updated_at=?3 WHERE id=?4 AND revision=?5",
                params![credential_ciphertext.into_bytes(), next_revision, now()?, id.to_string(), rotation.expected_revision],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "DELETE FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mail.rule_credential_rotated",
            &id.to_string(),
        )?;
        let result = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    /// Explicitly seed or change a disabled rule's UIDVALIDITY epoch after confirming its source
    /// and exact current cursor. Each UIDVALIDITY can be used only once for the rule.
    pub fn reset_mail_rule_cursor(
        &mut self,
        actor: &Principal,
        id: Uuid,
        reset: &MailCursorReset<'_>,
    ) -> Result<MailRuleView> {
        actor.admin()?;
        validate_source_confirmation(
            reset.source_host,
            reset.source_mailbox,
            reset.source_username,
        )?;
        if reset.expected_revision == 0
            || reset.new_uidvalidity == 0
            || (reset.expected_uidvalidity.is_none() && reset.expected_uid != 0)
            || reset.expected_uidvalidity == Some(0)
            || reset.expected_uidvalidity == Some(reset.new_uidvalidity)
        {
            return Err(Error::InvalidInput);
        }
        let next_revision = reset
            .expected_revision
            .checked_add(1)
            .filter(|revision| *revision <= i32::MAX as u32)
            .ok_or(Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let row: Option<MailUidResetRow> = tx
            .query_row(
                "SELECT host,port,mailbox,username,enabled,revision,uidvalidity,last_uid FROM mailbox_rules WHERE id=?1",
                [id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((host, port, mailbox, username, enabled, revision, uidvalidity, uid)) = row else {
            return Err(Error::NotFound);
        };
        if revision != reset.expected_revision
            || uidvalidity != reset.expected_uidvalidity
            || uid != reset.expected_uid
            || enabled
            || host != reset.source_host.to_ascii_lowercase()
            || port != reset.source_port
            || mailbox != reset.source_mailbox
            || username != reset.source_username
        {
            return Err(Error::Conflict);
        }
        let epoch_used: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM mailbox_rule_uidvalidity_history WHERE rule_id=?1 AND uidvalidity=?2)",
                params![id.to_string(), reset.new_uidvalidity],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if epoch_used {
            return Err(Error::Conflict);
        }
        let timestamp = now()?;
        if let Some(old_epoch) = uidvalidity {
            tx.execute(
                "INSERT OR IGNORE INTO mailbox_rule_uidvalidity_history(rule_id,uidvalidity,created_by,reason,created_at) VALUES(?1,?2,?3,'worker_first_use',?4)",
                params![id.to_string(), old_epoch, actor.user_id.to_string(), timestamp],
            )
            .map_err(storage)?;
        }
        let reason = if uidvalidity.is_some() {
            "admin_reset"
        } else {
            "initial_seed"
        };
        tx.execute(
            "INSERT INTO mailbox_rule_uidvalidity_history(rule_id,uidvalidity,created_by,reason,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![id.to_string(), reset.new_uidvalidity, actor.user_id.to_string(), reason, timestamp],
        )
        .map_err(storage)?;
        if tx.execute(
            "UPDATE mailbox_rules SET uidvalidity=?1,last_uid=?2,revision=?3,updated_at=?4 WHERE id=?5 AND revision=?6 AND uidvalidity IS ?7 AND last_uid=?8 AND enabled=0",
            params![reset.new_uidvalidity, reset.new_cursor_uid, next_revision, timestamp, id.to_string(), reset.expected_revision, reset.expected_uidvalidity, reset.expected_uid],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "DELETE FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "mail.rule_uidvalidity_reset",
            &id.to_string(),
        )?;
        let result = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    /// Record a fully hashed raw message that exceeded the MIME parser limit.
    /// The caller supplies no message body or attachments; its streaming fetch must be capped at
    /// MAX_MAIL_HASH_BYTES and provide the SHA-256 of the complete raw bytes.
    pub fn record_oversize_mail_rejection(
        &mut self,
        rule_id: Uuid,
        expected_revision: u32,
        uidvalidity: u32,
        uid: u32,
        message_size_bytes: u32,
        body_sha256: [u8; 32],
    ) -> Result<MailReceiptWrite> {
        self.record_mail_parser_result(&MailReceiptInput {
            rule_id,
            expected_revision,
            uidvalidity,
            uid,
            raw_size_bytes: message_size_bytes,
            raw_sha256: body_sha256,
            outcome: MailReceiptOutcome::Rejected,
            reason: MailReceiptReason::OversizeParse,
            task_id: None,
        })
    }

    /// Record a terminal parser outcome from bounded metadata only. This method never accepts
    /// raw message/header/body/attachment bytes and does not create a task or collaboration message.
    pub fn record_mail_parser_result(
        &mut self,
        receipt: &MailReceiptInput,
    ) -> Result<MailReceiptWrite> {
        let valid_result = match (receipt.outcome, receipt.reason) {
            (MailReceiptOutcome::Accepted, MailReceiptReason::None) => {
                (1..=MAX_MAIL_PARSE_BYTES).contains(&receipt.raw_size_bytes)
                    && receipt.raw_size_bytes <= MAX_MAIL_HASH_BYTES
            }
            (MailReceiptOutcome::Rejected, MailReceiptReason::MalformedMime)
            | (MailReceiptOutcome::Rejected, MailReceiptReason::UnsupportedMessage) => {
                receipt.raw_size_bytes <= MAX_MAIL_PARSE_BYTES
            }
            (MailReceiptOutcome::Rejected, MailReceiptReason::OversizeParse) => {
                receipt.raw_size_bytes > MAX_MAIL_PARSE_BYTES
                    && receipt.raw_size_bytes <= MAX_MAIL_HASH_BYTES
            }
            _ => false,
        };
        if receipt.expected_revision == 0
            || receipt.uidvalidity == 0
            || receipt.uid == 0
            || !valid_result
            || (receipt.outcome == MailReceiptOutcome::Rejected && receipt.task_id.is_some())
        {
            return Err(Error::InvalidInput);
        }
        let rule_id = receipt.rule_id;
        let uidvalidity = receipt.uidvalidity;
        let uid = receipt.uid;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let row: Option<MailReceiptBindingRow> = tx
            .query_row(
                "SELECT enabled,revision,uidvalidity,last_uid,authorization_token_id,room_id,agent_id,credential_ciphertext IS NOT NULL FROM mailbox_rules WHERE id=?1",
                [rule_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((
            enabled,
            revision,
            cursor_epoch,
            cursor_uid,
            token,
            room_id,
            agent_id,
            has_credential,
        )) = row
        else {
            return Err(Error::NotFound);
        };
        if revision != receipt.expected_revision {
            return Err(Error::Conflict);
        }
        if !enabled || !has_credential {
            return Err(Error::Forbidden);
        }
        let actor =
            super::collaboration::token_actor(&tx, uuid(token)?)?.ok_or(Error::Unauthorized)?;
        actor.admin()?;
        validate_actor(&tx, &actor)?;
        let room = uuid(room_id)?;
        super::collaboration::human_room(&tx, &actor, room)?;
        let bound_agent_id = uuid(agent_id)?;
        if !super::collaboration::member_agent(&tx, room, bound_agent_id)? {
            return Err(Error::Forbidden);
        }
        if cursor_epoch.is_some_and(|epoch| epoch != uidvalidity) {
            return Err(Error::Conflict);
        }

        if let Some(task_id) = receipt.task_id {
            let task_matches_agent: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND agent_id=?2)",
                    params![task_id.to_string(), bound_agent_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if !task_matches_agent {
                return Err(Error::Forbidden);
            }
        }
        if cursor_epoch.is_none() {
            let epoch_used: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM mailbox_rule_uidvalidity_history WHERE rule_id=?1 AND uidvalidity=?2)",
                    params![rule_id.to_string(), uidvalidity],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if epoch_used {
                return Err(Error::Conflict);
            }
        }

        let existing: Option<MailReceiptReplayRow> = tx
            .query_row(
                "SELECT body_sha256,message_size_bytes,reason,outcome,message_id,task_id FROM mailbox_rule_receipts WHERE rule_id=?1 AND uidvalidity=?2 AND uid=?3",
                params![rule_id.to_string(), uidvalidity, uid],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((digest, size, reason, outcome, message_id, task_id)) = existing {
            if digest.as_slice() == receipt.raw_sha256.as_slice()
                && size == receipt.raw_size_bytes
                && reason == receipt.reason.key()
                && outcome == receipt.outcome.key()
                && message_id.is_none()
                && task_id == receipt.task_id.map(|value| value.to_string())
                && cursor_epoch == Some(uidvalidity)
                && cursor_uid >= uid
            {
                tx.commit().map_err(storage)?;
                return Ok(MailReceiptWrite::Replayed);
            }
            return Err(Error::Conflict);
        }
        let reservation: Option<MailReceiptReservationRow> = tx
            .query_row(
                "SELECT uidvalidity,uid,body_sha256,message_size_bytes,expected_revision,expected_uidvalidity,expected_cursor_uid FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
                [rule_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((
            reserved_epoch,
            reserved_uid,
            digest,
            size,
            revision,
            expected_epoch,
            expected_cursor,
        )) = reservation
            && (reserved_epoch != uidvalidity
                || reserved_uid != uid
                || digest.as_slice() != receipt.raw_sha256.as_slice()
                || size != receipt.raw_size_bytes
                || revision != receipt.expected_revision
                || expected_epoch != cursor_epoch
                || expected_cursor != cursor_uid)
        {
            return Err(Error::Conflict);
        }
        if cursor_uid >= uid {
            return Err(Error::Conflict);
        }

        tx.execute(
            "INSERT OR IGNORE INTO mailbox_rule_uidvalidity_history(rule_id,uidvalidity,created_by,reason,created_at) VALUES(?1,?2,?3,'worker_first_use',?4)",
            params![rule_id.to_string(), uidvalidity, actor.user_id.to_string(), now()?],
        )
        .map_err(storage)?;
        tx.execute(
            "INSERT INTO mailbox_rule_receipts(rule_id,uidvalidity,uid,body_sha256,message_size_bytes,reason,outcome,task_id,received_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![rule_id.to_string(), uidvalidity, uid, receipt.raw_sha256.as_slice(), receipt.raw_size_bytes, receipt.reason.key(), receipt.outcome.key(), receipt.task_id.map(|value| value.to_string()), now()?],
        )
        .map_err(storage)?;
        if tx.execute(
            "UPDATE mailbox_rules SET uidvalidity=?1,last_uid=?2 WHERE id=?3 AND enabled=1 AND revision=?4 AND credential_ciphertext IS NOT NULL AND uidvalidity IS ?5 AND last_uid<?2",
            params![uidvalidity, uid, rule_id.to_string(), receipt.expected_revision, cursor_epoch],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "DELETE FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
            [rule_id.to_string()],
        )
        .map_err(storage)?;
        let audit_action = match receipt.outcome {
            MailReceiptOutcome::Accepted => "mail.parser_accepted",
            MailReceiptOutcome::Rejected => "mail.parser_rejected",
        };
        audit(
            &tx,
            "mail-poller",
            audit_action,
            &format!("{rule_id}/{uidvalidity}/{uid}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(MailReceiptWrite::Recorded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, EnqueueRequest, Execution, Role, Scope};

    const PASSWORD: &str = "synthetic-mail-password-never-return-this";

    #[test]
    fn mail_rule_is_default_off_encrypted_bound_to_org_and_admin_scoped() {
        let (directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&owner, "mail-agent", profile.id).unwrap();
        let reader = db
            .create_user(
                &owner,
                "mail-reader",
                &Secret::new("synthetic reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader).unwrap();
        assert!(matches!(db.mail_rules(&reader), Err(Error::Forbidden)));
        let secret = Secret::new(PASSWORD.into());
        let view = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        assert!(matches!(
            db.create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "IMAP.EXAMPLE.TEST",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                }
            ),
            Err(Error::Conflict)
        ));
        let other_profile = db
            .create_profile(&owner, "other-mail-agent", DriverKind::Mock, false)
            .unwrap();
        let other_agent = db
            .create_agent(&owner, "other-mail-agent", other_profile.id)
            .unwrap();
        let group = db
            .create_group_room(&owner, "Other mail room", &[other_agent.id])
            .unwrap();
        assert!(matches!(
            db.create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "other.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: group.id,
                    agent_id: agent.id,
                }
            ),
            Err(Error::Forbidden)
        ));
        assert!(!view.enabled);
        assert!(view.credential_configured);
        assert_eq!(view.cursor_uid, 0);
        let serialized = serde_json::to_string(&view).unwrap();
        assert!(!serialized.contains(PASSWORD));
        assert!(!serialized.contains("robot@example.test"));
        assert_eq!(db.mail_rules(&owner).unwrap(), vec![view.clone()]);

        let ciphertext: Vec<u8> = db
            .conn
            .query_row(
                "SELECT credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [view.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            !ciphertext
                .windows(PASSWORD.len())
                .any(|window| window == PASSWORD.as_bytes())
        );
        assert_eq!(
            db.key
                .open(&ciphertext, binding(org, view.id, 1).as_bytes())
                .unwrap()
                .expose(),
            PASSWORD
        );
        assert!(
            db.key
                .open(&ciphertext, binding(Uuid::new_v4(), view.id, 1).as_bytes())
                .is_err()
        );
        assert!(
            db.key
                .open(&ciphertext, binding(org, Uuid::new_v4(), 1).as_bytes())
                .is_err()
        );
        assert!(
            db.key
                .open(&ciphertext, binding(org, view.id, 2).as_bytes())
                .is_err()
        );

        let backup_path = directory.path().join("mail-rule-backup.sqlite");
        db.backup(&backup_path).unwrap();
        let backup = OrgStore::open(backup_path, store.key.clone()).unwrap();
        let backup_ciphertext: Vec<u8> = backup
            .conn
            .query_row(
                "SELECT credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [view.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(backup_ciphertext, ciphertext);
        assert_eq!(
            backup
                .key
                .open(&backup_ciphertext, binding(org, view.id, 1).as_bytes(),)
                .unwrap()
                .expose(),
            PASSWORD
        );
        assert!(
            botbook_auth::crypto::VaultKey::generate()
                .unwrap()
                .open(&backup_ciphertext, binding(org, view.id, 1).as_bytes(),)
                .is_err()
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn disable_revokes_ciphertext_and_cursor_receipts_are_bounded_and_idempotent() {
        let (_directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&owner, "mail-agent", profile.id).unwrap();
        let secret = Secret::new(PASSWORD.into());
        let created = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE mailbox_rules SET enabled=1 WHERE id=?1",
                [created.id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.disable_mail_rule(&owner, created.id, 2),
            Err(Error::Conflict)
        ));
        let disabled = db.disable_mail_rule(&owner, created.id, 1).unwrap();
        assert!(!disabled.enabled);
        assert_eq!(disabled.revision, 2);
        assert!(!disabled.credential_configured);
        assert!(matches!(
            db.disable_mail_rule(&owner, created.id, 1),
            Err(Error::Conflict)
        ));
        let ciphertext: Option<Vec<u8>> = db
            .conn
            .query_row(
                "SELECT credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [created.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(ciphertext.is_none());
        assert!(matches!(
            validate_config(
                "https://imap.example.test",
                "INBOX",
                "robot",
                &Secret::new(PASSWORD.into())
            ),
            Err(Error::InvalidInput)
        ));
        for host in ["localhost", "127.0.0.1", "127.1", "192.168.1.1"] {
            assert!(matches!(
                validate_config(host, "INBOX", "robot", &Secret::new(PASSWORD.into())),
                Err(Error::InvalidInput)
            ));
        }
        assert!(matches!(
            validate_config(
                "imap.example.test",
                "INBOX",
                "robot",
                &Secret::new("x".repeat(513))
            ),
            Err(Error::InvalidInput)
        ));

        db.conn.execute("INSERT INTO mailbox_rule_receipts(rule_id,uidvalidity,uid,body_sha256,outcome,received_at) VALUES(?1,1,1,zeroblob(32),'ignored',0)", [created.id.to_string()]).unwrap();
        assert!(db.conn.execute("INSERT INTO mailbox_rule_receipts(rule_id,uidvalidity,uid,body_sha256,outcome,received_at) VALUES(?1,1,1,zeroblob(32),'ignored',0)", [created.id.to_string()]).is_err());
        assert!(
            db.conn
                .execute(
                    "UPDATE mailbox_rules SET uidvalidity=0 WHERE id=?1",
                    [created.id.to_string()]
                )
                .is_err()
        );
        assert!(
            db.conn
                .execute(
                    "UPDATE mailbox_rules SET last_uid=4294967296 WHERE id=?1",
                    [created.id.to_string()]
                )
                .is_err()
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn mail_credential_rotation_is_revision_bound_encrypted_and_non_debuggable() {
        let (_directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-rotate-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db
            .create_agent(&owner, "mail-rotate-agent", profile.id)
            .unwrap();
        let first_secret = Secret::new("first synthetic mail password".into());
        let rule = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &first_secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        let old_ciphertext: Vec<u8> = db
            .conn
            .query_row(
                "SELECT credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let replacement = Secret::new("replacement synthetic mail password".into());
        assert!(!format!("{replacement:?}").contains(replacement.expose()));
        let reader_token = db
            .create_user(
                &owner,
                "mail-rotate-reader",
                &Secret::new("synthetic reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader_token).unwrap();
        assert!(matches!(
            db.rotate_mail_rule_credential(
                &reader,
                rule.id,
                &MailCredentialRotation {
                    expected_revision: 1,
                    credential: &replacement,
                }
            ),
            Err(Error::Forbidden)
        ));
        db.conn
            .execute_batch(
                "CREATE TRIGGER reject_mail_rotation_audit BEFORE INSERT ON audit WHEN NEW.action='mail.rule_credential_rotated' BEGIN SELECT RAISE(ABORT,'test_rotation_audit_failure'); END;",
            )
            .unwrap();
        assert!(
            db.rotate_mail_rule_credential(
                &owner,
                rule.id,
                &MailCredentialRotation {
                    expected_revision: 1,
                    credential: &replacement,
                },
            )
            .is_err()
        );
        db.conn
            .execute_batch("DROP TRIGGER reject_mail_rotation_audit;")
            .unwrap();
        let rolled_back: (u32, Option<Vec<u8>>) = db
            .conn
            .query_row(
                "SELECT revision,credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(rolled_back, (1, Some(old_ciphertext.clone())));
        let rotated = db
            .rotate_mail_rule_credential(
                &owner,
                rule.id,
                &MailCredentialRotation {
                    expected_revision: 1,
                    credential: &replacement,
                },
            )
            .unwrap();
        assert_eq!(rotated.revision, 2);
        assert!(!rotated.enabled);
        assert!(rotated.credential_configured);
        assert!(matches!(
            db.disable_mail_rule(&owner, rule.id, 1),
            Err(Error::Conflict)
        ));
        let new_ciphertext: Vec<u8> = db
            .conn
            .query_row(
                "SELECT credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_ne!(new_ciphertext, old_ciphertext);
        assert!(
            !new_ciphertext
                .windows(replacement.expose().len())
                .any(|window| window == replacement.expose().as_bytes())
        );
        assert_eq!(
            db.key
                .open(
                    &new_ciphertext,
                    binding(org, rule.id, rotated.revision).as_bytes(),
                )
                .unwrap()
                .expose(),
            replacement.expose()
        );
        assert!(
            db.key
                .open(&new_ciphertext, binding(org, rule.id, 1).as_bytes())
                .is_err()
        );
        assert_eq!(
            db.key
                .open(&old_ciphertext, binding(org, rule.id, 1).as_bytes())
                .unwrap()
                .expose(),
            first_secret.expose()
        );
        assert!(matches!(
            db.rotate_mail_rule_credential(
                &owner,
                rule.id,
                &MailCredentialRotation {
                    expected_revision: 1,
                    credential: &replacement,
                }
            ),
            Err(Error::Conflict)
        ));
        let disabled = db.disable_mail_rule(&owner, rule.id, 2).unwrap();
        assert_eq!(disabled.revision, 3);
        assert!(!disabled.credential_configured);
        assert!(matches!(
            db.rotate_mail_rule_credential(
                &owner,
                rule.id,
                &MailCredentialRotation {
                    expected_revision: 2,
                    credential: &replacement,
                }
            ),
            Err(Error::Conflict)
        ));
        let reconfigured = db
            .rotate_mail_rule_credential(
                &owner,
                rule.id,
                &MailCredentialRotation {
                    expected_revision: 3,
                    credential: &replacement,
                },
            )
            .unwrap();
        assert_eq!(reconfigured.revision, 4);
        assert!(!reconfigured.enabled);
        assert!(reconfigured.credential_configured);
        let current_ciphertext: Vec<u8> = db
            .conn
            .query_row(
                "SELECT credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        db.conn
            .execute_batch(
                "CREATE TRIGGER reject_mail_revoke_audit BEFORE INSERT ON audit WHEN NEW.action='mail.rule_credential_revoked' BEGIN SELECT RAISE(ABORT,'test_revoke_audit_failure'); END;",
            )
            .unwrap();
        assert!(db.disable_mail_rule(&owner, rule.id, 4).is_err());
        db.conn
            .execute_batch("DROP TRIGGER reject_mail_revoke_audit;")
            .unwrap();
        let revoke_rollback: (u32, Option<Vec<u8>>) = db
            .conn
            .query_row(
                "SELECT revision,credential_ciphertext FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(revoke_rollback, (4, Some(current_ciphertext.clone())));
        let revoked = db.disable_mail_rule(&owner, rule.id, 4).unwrap();
        assert_eq!(revoked.revision, 5);
        assert!(!revoked.credential_configured);
        let audit_safe: bool = db
            .conn
            .query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM audit WHERE action IN ('mail.rule_credential_rotated','mail.rule_credential_revoked') AND target LIKE '%robot@example.test%')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(audit_safe);
        let audit_rows: Vec<(String, String, String, String, String)> = {
            let mut statement = db
                .conn
                .prepare(
                    "SELECT actor,action,target,previous_hash,hash FROM audit WHERE action IN ('mail.rule_credential_rotated','mail.rule_credential_revoked')",
                )
                .unwrap();
            statement
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                })
                .unwrap()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap()
        };
        let audit_text = audit_rows
            .iter()
            .flat_map(|row| [&row.0, &row.1, &row.2, &row.3, &row.4])
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        let old_ciphertext_hex = old_ciphertext
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let new_ciphertext_hex = new_ciphertext
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let current_ciphertext_hex = current_ciphertext
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert!(!audit_text.contains(first_secret.expose()));
        assert!(!audit_text.contains(replacement.expose()));
        assert!(!audit_text.contains(old_ciphertext_hex.as_str()));
        assert!(!audit_text.contains(new_ciphertext_hex.as_str()));
        assert!(!audit_text.contains(current_ciphertext_hex.as_str()));
        db.verify_audit().unwrap();
    }

    #[test]
    fn oversize_rejection_hash_size_and_cursor_commit_atomically_and_replay_once() {
        let (_directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-oversize-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db
            .create_agent(&owner, "mail-oversize-agent", profile.id)
            .unwrap();
        let secret = Secret::new(PASSWORD.into());
        let rule = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        let digest = [0x5a; 32];
        assert!(matches!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_PARSE_BYTES + 1,
                digest,
            ),
            Err(Error::Forbidden)
        ));
        db.conn
            .execute(
                "UPDATE mailbox_rules SET enabled=1 WHERE id=?1",
                [rule.id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_PARSE_BYTES,
                digest,
            ),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_HASH_BYTES + 1,
                digest,
            ),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            db.record_oversize_mail_rejection(rule.id, rule.revision, 0, 12, 2_000_000, digest),
            Err(Error::InvalidInput)
        ));

        db.conn.execute_batch(
            "CREATE TRIGGER reject_mail_cursor BEFORE UPDATE OF last_uid ON mailbox_rules WHEN NEW.last_uid>OLD.last_uid BEGIN SELECT RAISE(ABORT,'test_cursor_failure'); END;",
        ).unwrap();
        assert!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_PARSE_BYTES + 100,
                digest,
            )
            .is_err()
        );
        let after_rollback: (u32, Option<u32>, i64, i64) = db.conn.query_row(
            "SELECT last_uid,uidvalidity,(SELECT COUNT(*) FROM mailbox_rule_receipts WHERE rule_id=?1),(SELECT COUNT(*) FROM mailbox_rule_uidvalidity_history WHERE rule_id=?1) FROM mailbox_rules WHERE id=?1",
            [rule.id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).unwrap();
        assert_eq!(after_rollback, (0, None, 0, 0));
        db.conn
            .execute_batch("DROP TRIGGER reject_mail_cursor;")
            .unwrap();

        assert_eq!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_PARSE_BYTES + 100,
                digest,
            )
            .unwrap(),
            MailReceiptWrite::Recorded
        );
        assert_eq!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_PARSE_BYTES + 100,
                digest,
            )
            .unwrap(),
            MailReceiptWrite::Replayed
        );
        assert!(matches!(
            db.record_oversize_mail_rejection(
                rule.id,
                rule.revision,
                77,
                12,
                MAX_MAIL_PARSE_BYTES + 100,
                [0xa5; 32],
            ),
            Err(Error::Conflict)
        ));
        let stored: (Vec<u8>, u32, String, String, Option<String>, Option<String>) = db.conn.query_row(
            "SELECT body_sha256,message_size_bytes,reason,outcome,message_id,task_id FROM mailbox_rule_receipts WHERE rule_id=?1 AND uidvalidity=77 AND uid=12",
            [rule.id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
        ).unwrap();
        assert_eq!(
            stored,
            (
                digest.to_vec(),
                MAX_MAIL_PARSE_BYTES + 100,
                "oversize_parse".into(),
                "rejected".into(),
                None,
                None
            )
        );
        let cursor: (Option<u32>, u32) = db
            .conn
            .query_row(
                "SELECT uidvalidity,last_uid FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(cursor, (Some(77), 12));
        let mut columns = db
            .conn
            .prepare("PRAGMA table_info(mailbox_rule_receipts)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        columns.sort();
        assert!(
            !columns
                .iter()
                .any(|name| name.contains("attachment") || name == "raw_message")
        );
        assert_eq!(
            db.conn
                .query_row(
                    "SELECT COUNT(*) FROM collaboration_messages WHERE content LIKE '%synthetic-mail-password-never-return-this%'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            0
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn parser_receipts_are_metadata_only_atomic_and_idempotent() {
        let (_directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-parser-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db
            .create_agent(&owner, "mail-parser-agent", profile.id)
            .unwrap();
        let secret = Secret::new(PASSWORD.into());
        let rule = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE mailbox_rules SET enabled=1 WHERE id=?1",
                [rule.id.to_string()],
            )
            .unwrap();
        let task = db
            .enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "pre-existing task reference",
                    shared: false,
                    approval: false,
                    key: "mail-receipt-task",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        let message_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM collaboration_messages", [], |row| {
                row.get(0)
            })
            .unwrap();
        let accepted = MailReceiptInput {
            rule_id: rule.id,
            expected_revision: rule.revision,
            uidvalidity: 91,
            uid: 1,
            raw_size_bytes: 512,
            raw_sha256: [0x4c; 32],
            outcome: MailReceiptOutcome::Accepted,
            reason: MailReceiptReason::None,
            task_id: Some(task.id),
        };
        assert_eq!(
            db.record_mail_parser_result(&accepted).unwrap(),
            MailReceiptWrite::Recorded
        );
        assert_eq!(
            db.record_mail_parser_result(&accepted).unwrap(),
            MailReceiptWrite::Replayed
        );
        assert!(matches!(
            db.record_mail_parser_result(&MailReceiptInput {
                raw_sha256: [0x4d; 32],
                ..accepted
            }),
            Err(Error::Conflict)
        ));

        let rejected = MailReceiptInput {
            uid: 2,
            raw_size_bytes: 256,
            raw_sha256: [0x5d; 32],
            outcome: MailReceiptOutcome::Rejected,
            reason: MailReceiptReason::MalformedMime,
            task_id: None,
            ..accepted
        };
        assert_eq!(
            db.record_mail_parser_result(&rejected).unwrap(),
            MailReceiptWrite::Recorded
        );
        assert!(matches!(
            db.record_mail_parser_result(&MailReceiptInput {
                task_id: Some(task.id),
                ..rejected
            }),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            db.record_mail_parser_result(&MailReceiptInput {
                reason: MailReceiptReason::MalformedMime,
                ..accepted
            }),
            Err(Error::InvalidInput)
        ));

        let other_profile = db
            .create_profile(&owner, "other-mail-agent", DriverKind::Mock, false)
            .unwrap();
        let other_agent = db
            .create_agent(&owner, "other-mail-agent", other_profile.id)
            .unwrap();
        let other_task = db
            .enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "different agent task",
                    shared: false,
                    approval: false,
                    key: "other-mail-task",
                    execution: &Execution::Mock,
                    agent_id: Some(other_agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        let task_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        assert!(matches!(
            db.record_mail_parser_result(&MailReceiptInput {
                uid: 3,
                raw_sha256: [0x6e; 32],
                task_id: Some(other_task.id),
                ..accepted
            }),
            Err(Error::Forbidden)
        ));

        db.conn
            .execute_batch(
                "CREATE TRIGGER reject_mail_parser_audit BEFORE INSERT ON audit WHEN NEW.action='mail.parser_rejected' BEGIN SELECT RAISE(ABORT,'test_audit_failure'); END;",
            )
            .unwrap();
        assert!(
            db.record_mail_parser_result(&MailReceiptInput {
                uid: 3,
                raw_size_bytes: 128,
                raw_sha256: [0x6e; 32],
                outcome: MailReceiptOutcome::Rejected,
                reason: MailReceiptReason::UnsupportedMessage,
                task_id: None,
                ..accepted
            })
            .is_err()
        );
        db.conn
            .execute_batch("DROP TRIGGER reject_mail_parser_audit;")
            .unwrap();

        let stored: Vec<MailReceiptTestRow> = {
            let mut statement = db.conn.prepare(
                "SELECT uid,body_sha256,message_size_bytes,reason,outcome,task_id FROM mailbox_rule_receipts WHERE rule_id=?1 ORDER BY uid",
            ).unwrap();
            statement
                .query_map([rule.id.to_string()], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })
                .unwrap()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            stored,
            vec![
                (
                    1,
                    [0x4c; 32].to_vec(),
                    512,
                    "none".into(),
                    "accepted".into(),
                    Some(task.id.to_string()),
                ),
                (
                    2,
                    [0x5d; 32].to_vec(),
                    256,
                    "malformed_mime".into(),
                    "rejected".into(),
                    None,
                ),
            ]
        );
        let cursor: (Option<u32>, u32) = db
            .conn
            .query_row(
                "SELECT uidvalidity,last_uid FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(cursor, (Some(91), 2));
        let task_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        let message_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM collaboration_messages", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(task_count_after, task_count_before);
        assert_eq!(message_count_after, message_count_before);
        assert_eq!(
            db.conn
                .query_row(
                    "SELECT COUNT(*) FROM audit WHERE action IN ('mail.parser_accepted','mail.parser_rejected') AND target LIKE '%robot@example.test%'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            0
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically() {
        let (_directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-reservation-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db
            .create_agent(&owner, "mail-reservation-agent", profile.id)
            .unwrap();
        let secret = Secret::new(PASSWORD.into());
        let rule = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap-reservation.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE mailbox_rules SET enabled=1 WHERE id=?1",
                [rule.id.to_string()],
            )
            .unwrap();
        let tasks_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        let reservation = MailReceiptReservationInput {
            rule_id: rule.id,
            expected_revision: rule.revision,
            expected_uidvalidity: None,
            expected_cursor_uid: 0,
            uidvalidity: 77,
            uid: 12,
            raw_size_bytes: 128,
            raw_sha256: [0x6d; 32],
        };

        db.conn
            .execute_batch(
                "CREATE TRIGGER reject_reserved_intent_audit BEFORE INSERT ON audit WHEN NEW.action='mail.receipt_reserved' BEGIN SELECT RAISE(ABORT,'test_reservation_audit_failure'); END;",
            )
            .unwrap();
        assert!(db.reserve_mail_receipt(&reservation).is_err());
        let failed_reservation: (i64, Option<u32>, u32) = db
            .conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM mailbox_rule_receipt_reservations WHERE rule_id=?1),uidvalidity,last_uid FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(failed_reservation, (0, None, 0));
        db.conn
            .execute_batch("DROP TRIGGER reject_reserved_intent_audit;")
            .unwrap();

        assert_eq!(
            db.reserve_mail_receipt(&reservation).unwrap(),
            MailReceiptReservationStatus::Reserved
        );
        assert_eq!(
            db.reserve_mail_receipt(&reservation).unwrap(),
            MailReceiptReservationStatus::Resumed
        );
        assert!(matches!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                uid: 13,
                ..reservation
            }),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                raw_sha256: [0xb6; 32],
                ..reservation
            }),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                expected_revision: reservation.expected_revision + 1,
                ..reservation
            }),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                expected_cursor_uid: 1,
                ..reservation
            }),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                expected_uidvalidity: Some(77),
                ..reservation
            }),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                raw_size_bytes: MAX_MAIL_HASH_BYTES + 1,
                ..reservation
            }),
            Err(Error::InvalidInput)
        ));
        let checkpoint: (Option<u32>, u32, i64, i64) = db
            .conn
            .query_row(
                "SELECT uidvalidity,last_uid,(SELECT COUNT(*) FROM mailbox_rule_receipt_reservations WHERE rule_id=?1),(SELECT COUNT(*) FROM mailbox_rule_receipts WHERE rule_id=?1) FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(checkpoint, (None, 0, 1, 0));
        let mut reservation_table_info = db
            .conn
            .prepare("PRAGMA table_info(mailbox_rule_receipt_reservations)")
            .unwrap();
        let reservation_columns: Vec<String> = reservation_table_info
            .query_map([], |row| row.get(1))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert!(!reservation_columns.iter().any(|column| {
            matches!(
                column.as_str(),
                "raw_message" | "headers" | "body" | "attachment" | "message_id" | "task_id"
            )
        }));
        drop(reservation_table_info);
        drop(db);

        let mut db = store.open(org).unwrap();
        assert_eq!(
            db.reserve_mail_receipt(&reservation).unwrap(),
            MailReceiptReservationStatus::Resumed
        );
        let receipt = MailReceiptInput {
            rule_id: rule.id,
            expected_revision: rule.revision,
            uidvalidity: reservation.uidvalidity,
            uid: reservation.uid,
            raw_size_bytes: reservation.raw_size_bytes,
            raw_sha256: reservation.raw_sha256,
            outcome: MailReceiptOutcome::Accepted,
            reason: MailReceiptReason::None,
            task_id: None,
        };
        db.conn.execute_batch(
            "CREATE TRIGGER reject_reserved_mail_audit BEFORE INSERT ON audit WHEN NEW.action='mail.parser_accepted' BEGIN SELECT RAISE(ABORT,'test_reserved_audit_failure'); END;",
        ).unwrap();
        assert!(db.record_mail_parser_result(&receipt).is_err());
        let after_rollback: (Option<u32>, u32, i64, i64) = db
            .conn
            .query_row(
                "SELECT uidvalidity,last_uid,(SELECT COUNT(*) FROM mailbox_rule_receipt_reservations WHERE rule_id=?1),(SELECT COUNT(*) FROM mailbox_rule_receipts WHERE rule_id=?1) FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(after_rollback, (None, 0, 1, 0));
        db.conn
            .execute_batch("DROP TRIGGER reject_reserved_mail_audit;")
            .unwrap();

        assert_eq!(
            db.record_mail_parser_result(&receipt).unwrap(),
            MailReceiptWrite::Recorded
        );
        let finalized: (Option<u32>, u32, i64, i64, i64) = db
            .conn
            .query_row(
                "SELECT uidvalidity,last_uid,(SELECT COUNT(*) FROM mailbox_rule_receipt_reservations WHERE rule_id=?1),(SELECT COUNT(*) FROM mailbox_rule_receipts WHERE rule_id=?1),(SELECT COUNT(*) FROM tasks) FROM mailbox_rules WHERE id=?1",
                [rule.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .unwrap();
        assert_eq!(finalized, (Some(77), 12, 0, 1, tasks_before));
        drop(db);

        let mut db = store.open(org).unwrap();
        assert_eq!(
            db.record_mail_parser_result(&receipt).unwrap(),
            MailReceiptWrite::Replayed
        );
        assert_eq!(
            db.reserve_mail_receipt(&MailReceiptReservationInput {
                expected_uidvalidity: Some(77),
                expected_cursor_uid: 12,
                ..reservation
            })
            .unwrap(),
            MailReceiptReservationStatus::AlreadyCommitted
        );

        let pending_next_uid = MailReceiptReservationInput {
            expected_uidvalidity: Some(77),
            expected_cursor_uid: 12,
            uid: 15,
            raw_sha256: [0x6e; 32],
            ..reservation
        };
        assert_eq!(
            db.reserve_mail_receipt(&pending_next_uid).unwrap(),
            MailReceiptReservationStatus::Reserved
        );
        let disabled = db
            .disable_mail_rule(&owner, rule.id, rule.revision)
            .unwrap();
        let reservations: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM mailbox_rule_receipt_reservations WHERE rule_id=?1",
                [rule.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(reservations, 0);
        let reseeded = db
            .reset_mail_rule_cursor(
                &owner,
                rule.id,
                &MailCursorReset {
                    expected_revision: disabled.revision,
                    expected_uidvalidity: Some(77),
                    expected_uid: 12,
                    source_host: "imap-reservation.example.test",
                    source_port: 993,
                    source_mailbox: "INBOX",
                    source_username: "robot@example.test",
                    new_uidvalidity: 78,
                    new_cursor_uid: 0,
                },
            )
            .unwrap();
        assert_eq!(reseeded.cursor_uidvalidity, Some(78));
        assert_eq!(reseeded.cursor_uid, 0);
        assert_eq!(
            db.conn
                .query_row(
                    "SELECT COUNT(*) FROM mailbox_rule_receipts WHERE rule_id=?1 AND uidvalidity=77",
                    [rule.id.to_string()],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            1
        );
        assert_eq!(
            db.conn
                .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            tasks_before
        );

        let second_rule = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap-second-reservation.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE mailbox_rules SET enabled=1 WHERE id=?1",
                [second_rule.id.to_string()],
            )
            .unwrap();
        let other_rule_reservation = MailReceiptReservationInput {
            rule_id: second_rule.id,
            expected_revision: second_rule.revision,
            expected_uidvalidity: None,
            expected_cursor_uid: 0,
            uidvalidity: 77,
            uid: 12,
            raw_size_bytes: 128,
            raw_sha256: [0x6d; 32],
        };
        assert_eq!(
            db.reserve_mail_receipt(&other_rule_reservation).unwrap(),
            MailReceiptReservationStatus::Reserved
        );
        let (_other_directory, other_store, other_org, _other_token) = crate::tests::fixture();
        let mut other_db = other_store.open(other_org).unwrap();
        assert!(matches!(
            other_db.reserve_mail_receipt(&MailReceiptReservationInput {
                rule_id: second_rule.id,
                ..other_rule_reservation
            }),
            Err(Error::NotFound)
        ));
        db.verify_audit().unwrap();
    }

    #[test]
    fn mail_uidvalidity_reset_is_admin_source_revision_and_epoch_bound() {
        let (_directory, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let profile = db
            .create_profile(&owner, "mail-reset-agent", DriverKind::Mock, false)
            .unwrap();
        let agent = db
            .create_agent(&owner, "mail-reset-agent", profile.id)
            .unwrap();
        let secret = Secret::new(PASSWORD.into());
        let rule = db
            .create_mail_rule(
                &owner,
                &MailRuleCreate {
                    host: "imap.example.test",
                    transport: MailTransport::ImplicitTls,
                    mailbox: "INBOX",
                    username: "robot@example.test",
                    credential: &secret,
                    room_id: room,
                    agent_id: agent.id,
                },
            )
            .unwrap();
        let reader_token = db
            .create_user(
                &owner,
                "mail-reset-reader",
                &Secret::new("synthetic reader secret".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader_token).unwrap();
        let initial = MailCursorReset {
            expected_revision: 1,
            expected_uidvalidity: None,
            expected_uid: 0,
            source_host: "IMAP.EXAMPLE.TEST",
            source_port: 993,
            source_mailbox: "INBOX",
            source_username: "robot@example.test",
            new_uidvalidity: 100,
            new_cursor_uid: 50,
        };
        assert!(matches!(
            db.reset_mail_rule_cursor(&reader, rule.id, &initial),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.reset_mail_rule_cursor(
                &owner,
                rule.id,
                &MailCursorReset {
                    source_username: "other@example.test",
                    ..initial
                }
            ),
            Err(Error::Conflict)
        ));
        let seeded = db
            .reset_mail_rule_cursor(&owner, rule.id, &initial)
            .unwrap();
        assert_eq!(seeded.revision, 2);
        assert_eq!(seeded.cursor_uidvalidity, Some(100));
        assert_eq!(seeded.cursor_uid, 50);
        assert!(matches!(
            db.reset_mail_rule_cursor(&owner, rule.id, &initial),
            Err(Error::Conflict)
        ));
        let no_body_digest = [0x37_u8; 32];
        db.conn.execute(
            "INSERT INTO mailbox_rule_receipts(rule_id,uidvalidity,uid,body_sha256,outcome,received_at) VALUES(?1,100,51,?2,'ignored',0)",
            params![rule.id.to_string(), no_body_digest.as_slice()],
        ).unwrap();
        let reset = MailCursorReset {
            expected_revision: 2,
            expected_uidvalidity: Some(100),
            expected_uid: 50,
            source_host: "imap.example.test",
            source_port: 993,
            source_mailbox: "INBOX",
            source_username: "robot@example.test",
            new_uidvalidity: 101,
            new_cursor_uid: 0,
        };
        let reseeded = db.reset_mail_rule_cursor(&owner, rule.id, &reset).unwrap();
        assert_eq!(reseeded.revision, 3);
        assert_eq!(reseeded.cursor_uidvalidity, Some(101));
        assert_eq!(reseeded.cursor_uid, 0);
        let old_receipts: i64 = db.conn.query_row(
            "SELECT COUNT(*) FROM mailbox_rule_receipts WHERE rule_id=?1 AND uidvalidity=100 AND uid=51",
            [rule.id.to_string()],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(old_receipts, 1);
        let reused_epoch = MailCursorReset {
            expected_revision: 3,
            expected_uidvalidity: Some(101),
            expected_uid: 0,
            new_uidvalidity: 100,
            new_cursor_uid: 0,
            ..reset
        };
        assert!(matches!(
            db.reset_mail_rule_cursor(&owner, rule.id, &reused_epoch),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.reset_mail_rule_cursor(
                &owner,
                rule.id,
                &MailCursorReset {
                    expected_revision: 2,
                    expected_uidvalidity: Some(100),
                    expected_uid: 50,
                    new_uidvalidity: 102,
                    new_cursor_uid: 0,
                    ..reset
                }
            ),
            Err(Error::Conflict)
        ));
        let history: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM mailbox_rule_uidvalidity_history WHERE rule_id=?1",
                [rule.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(history, 2);
        let audit_target_has_username: bool = db.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM audit WHERE action='mail.rule_uidvalidity_reset' AND target LIKE '%robot@example.test%')",
            [],
            |row| row.get(0),
        ).unwrap();
        assert!(!audit_target_has_username);
        db.verify_audit().unwrap();
    }
}
