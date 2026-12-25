//! One SQLite WAL database per organization; mutations and their audit records commit together.
use botbook_auth::{digest, hash_password};
use botbook_core::{
    EnqueueRequest, Error, Event, Execution, Principal, Result, Role, Scope, Secret, Task, Uuid,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub mod access_rules;
mod agent_material;
mod agent_removal;
mod approvals;
pub mod artifacts;
pub mod auto_backup;
pub mod bridges;
mod budgets;
mod bus;
mod chat_questions;
mod collaboration;
mod dashboard;
mod departments;
pub mod diagnostic_forwarding;
pub mod diagnostics;
pub mod endpoints;
pub mod fresh_start;
mod history;
mod identity;
mod inefficiency;
mod keystore;
pub mod letta;
mod lifecycle;
mod mail;
mod mfa;
mod node_certificates;
pub mod plugins;
mod preferences;
mod proactivity;
mod profiles;
pub mod remote_artifacts;
mod remote_desktop;
#[cfg(test)]
mod resilience_tests;
mod results;
mod routes;
pub mod runner_lease_ledger;
mod schedules;
mod sessions;
mod skills;
mod taint;
mod task_list;
mod telegram;
mod telegram_delivery;
mod tools;
mod trusted_devices;
pub mod ui_documents;
mod usage;
mod webhooks;

pub use botbook_core::MailReceiptReservationStatus;
pub use mail::{MailDeliveryWrite, MailReceiptWrite};
pub use node_certificates::{certificate_der_matches_pin, validate_sha256_fingerprint};
pub use remote_desktop::{
    MAX_REMOTE_DESKTOP_CONTROL_TTL_SECONDS, MAX_REMOTE_DESKTOP_SESSION_TTL_SECONDS,
};
pub use skills::AgentSkillInput;
pub use tools::TaskToolCheckpoint;
pub use webhooks::{InboundWebhook, InboundWebhookSetup, WebhookAccepted};

const SCHEMA_VERSION: i64 = 66;

fn storage(_: impl std::fmt::Debug) -> Error {
    Error::Storage
}
fn log_skipped_row(kind: &str, id: &str, error: &Error) {
    botbook_core::log::emit(
        botbook_core::log::Level::Error,
        "store_row_skipped",
        serde_json::json!({"row": kind, "id": id, "error": error.to_string()}),
    );
}
/// Runs one row of a batch under a savepoint: a row which fails is rolled back, logged and
/// skipped (`None`), so it cannot stop the rows after it.
fn isolated<T>(
    tx: &Transaction<'_>,
    kind: &str,
    id: &str,
    row: impl FnOnce() -> Result<T>,
) -> Result<Option<T>> {
    tx.execute_batch("SAVEPOINT batch_row").map_err(storage)?;
    match row() {
        Ok(value) => {
            tx.execute_batch("RELEASE batch_row").map_err(storage)?;
            Ok(Some(value))
        }
        Err(error) if error.stops_server() => Err(error),
        Err(error) => {
            tx.execute_batch("ROLLBACK TO batch_row; RELEASE batch_row")
                .map_err(storage)?;
            log_skipped_row(kind, id, &error);
            Ok(None)
        }
    }
}
fn now() -> Result<i64> {
    let value = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(storage)?
        .as_secs();
    i64::try_from(value).map_err(storage)
}
fn uuid(value: String) -> Result<Uuid> {
    Uuid::parse_str(&value).map_err(storage)
}
/// Fail closed when the user_version collides with known standalone phase migration branches.
/// Fingerprints use table columns plus named migration indexes/triggers rather than SQL text formatting.
fn validate_migration_lineage(conn: &Connection, version: i64) -> Result<()> {
    if !(36..=38).contains(&version)
        && !(40..=43).contains(&version)
        && !(47..=66).contains(&version)
    {
        return Ok(());
    }
    fn has_column(conn: &Connection, table: &str, expected: &str) -> Result<bool> {
        let mut statement = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(storage)?;
        let columns = statement
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(columns.iter().any(|name| name == expected))
    }
    fn columns(conn: &Connection, table: &str, expected: &[&str]) -> Result<bool> {
        let mut statement = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(storage)?;
        let actual = statement
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(actual
            .iter()
            .map(String::as_str)
            .eq(expected.iter().copied()))
    }
    fn object(conn: &Connection, kind: &str, name: &str) -> Result<bool> {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type=?1 AND name=?2)",
            params![kind, name],
            |row| row.get(0),
        )
        .map_err(storage)
    }
    fn table(conn: &Connection, name: &str, cols: &[&str]) -> Result<bool> {
        Ok(object(conn, "table", name)? && columns(conn, name, cols)?)
    }
    fn named_objects(conn: &Connection, objects: &[(&str, &str)]) -> Result<bool> {
        for (kind, name) in objects {
            if !object(conn, kind, name)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    let result = table(
        conn,
        "agent_result_schema_assignments",
        &["agent_id", "revision", "updated_by", "updated_at"],
    )? && table(
        conn,
        "agent_result_schema_links",
        &["agent_id", "schema_id"],
    )? && named_objects(conn, &[("index", "agent_result_schema_links_schema")])?;
    let chat = table(
        conn,
        "collaboration_chat_questions",
        &[
            "id",
            "room_id",
            "message_id",
            "created_by",
            "idempotency_key",
            "request_hash",
            "prompt",
            "kind",
            "choices_json",
            "created_at",
            "expires_at",
            "answered_at",
            "answer_json",
            "answered_by",
            "answer_idempotency_key",
            "answer_hash",
        ],
    )? && named_objects(
        conn,
        &[
            ("index", "collaboration_chat_questions_room_message"),
            ("index", "collaboration_chat_questions_expiry"),
            (
                "trigger",
                "collaboration_chat_question_definition_immutable",
            ),
            ("trigger", "collaboration_chat_question_answer_immutable"),
        ],
    )?;
    let delegation = table(
        conn,
        "lead_delegation_permissions",
        &[
            "lead_agent_id",
            "allow_create",
            "allow_remove",
            "allow_call",
            "max_children",
            "revision",
            "updated_by",
            "authorization_token_id",
        ],
    )? && table(
        conn,
        "lead_delegation_children",
        &[
            "lead_agent_id",
            "child_agent_id",
            "created_by_task_id",
            "active",
            "created_at",
            "removed_at",
        ],
    )? && named_objects(conn, &[("index", "lead_delegation_children_active")])?;
    let mail_receipt_columns: &[&str] = if version >= 42 {
        &[
            "rule_id",
            "uidvalidity",
            "uid",
            "body_sha256",
            "message_size_bytes",
            "reason",
            "outcome",
            "message_id",
            "task_id",
            "received_at",
            "rule_revision",
        ]
    } else {
        &[
            "rule_id",
            "uidvalidity",
            "uid",
            "body_sha256",
            "message_size_bytes",
            "reason",
            "outcome",
            "message_id",
            "task_id",
            "received_at",
        ]
    };
    let mail = table(
        conn,
        "mailbox_rules",
        &[
            "id",
            "host",
            "port",
            "transport",
            "mailbox",
            "username",
            "credential_ciphertext",
            "room_id",
            "agent_id",
            "authorization_token_id",
            "created_by",
            "enabled",
            "uidvalidity",
            "last_uid",
            "revision",
            "created_at",
            "updated_at",
        ],
    )? && table(conn, "mailbox_rule_receipts", mail_receipt_columns)?
        && table(
            conn,
            "mailbox_rule_uidvalidity_history",
            &[
                "rule_id",
                "uidvalidity",
                "created_by",
                "reason",
                "created_at",
            ],
        )?
        && named_objects(
            conn,
            &[
                ("index", "mailbox_rules_room"),
                ("index", "mailbox_rules_source"),
                ("index", "mailbox_rule_uidvalidity_history_rule"),
            ],
        )?;
    let mail_reservations = table(
        conn,
        "mailbox_rule_receipt_reservations",
        &[
            "rule_id",
            "uidvalidity",
            "uid",
            "body_sha256",
            "message_size_bytes",
            "expected_revision",
            "expected_uidvalidity",
            "expected_cursor_uid",
            "reserved_at",
        ],
    )?;
    let mail_task_revision = table(
        conn,
        "mailbox_rule_receipts",
        &[
            "rule_id",
            "uidvalidity",
            "uid",
            "body_sha256",
            "message_size_bytes",
            "reason",
            "outcome",
            "message_id",
            "task_id",
            "received_at",
            "rule_revision",
        ],
    )?;
    let mail_message_sources = table(
        conn,
        "collaboration_mail_message_sources",
        &["message_id", "rule_id", "configured_by", "created_at"],
    )? && named_objects(
        conn,
        &[
            ("trigger", "collaboration_mail_source_must_match_message"),
            ("trigger", "collaboration_mail_source_identity_immutable"),
            ("trigger", "collaboration_mail_source_no_delete"),
        ],
    )?;
    let skills = table(
        conn,
        "agent_skills",
        &[
            "agent_id",
            "skill_key",
            "name",
            "description",
            "body",
            "revision",
            "updated_by",
            "updated_at",
        ],
    )? && table(
        conn,
        "task_skill_snapshots",
        &[
            "task_id",
            "agent_id",
            "skill_key",
            "name",
            "description",
            "body",
            "revision",
            "snapshot_at",
        ],
    )? && named_objects(conn, &[("index", "task_skill_snapshots_agent_task")])?;

    let chat_marker = object(conn, "table", "collaboration_chat_questions")?
        || object(conn, "index", "collaboration_chat_questions_room_message")?
        || object(conn, "index", "collaboration_chat_questions_expiry")?
        || object(
            conn,
            "trigger",
            "collaboration_chat_question_definition_immutable",
        )?
        || object(
            conn,
            "trigger",
            "collaboration_chat_question_answer_immutable",
        )?;
    let delegation_marker = object(conn, "table", "lead_delegation_permissions")?
        || object(conn, "table", "lead_delegation_children")?
        || object(conn, "index", "lead_delegation_children_active")?;
    let task_questions = object(conn, "table", "task_chat_questions")?
        || object(conn, "table", "task_chat_question_suspensions")?
        || object(conn, "index", "task_chat_questions_task")?
        || object(conn, "index", "task_chat_question_suspensions_question")?
        || object(
            conn,
            "trigger",
            "task_chat_question_provenance_immutable_update",
        )?
        || object(
            conn,
            "trigger",
            "task_chat_question_provenance_immutable_delete",
        )?;
    let skills_marker = object(conn, "table", "agent_skills")?
        || object(conn, "table", "task_skill_snapshots")?
        || object(conn, "index", "task_skill_snapshots_agent_task")?;
    let mut schedule_columns = vec![
        "id",
        "room_id",
        "agent_id",
        "profile_id",
        "created_by",
        "authorization_token_id",
        "prompt",
        "interval_seconds",
        "max_runs_per_hour",
        "allow_unknown_budget",
        "enabled",
        "next_run_at",
        "revision",
        "created_at",
    ];
    if has_column(conn, "scheduled_agent_tasks", "proactive_level")? {
        schedule_columns.push("proactive_level");
    }
    let schedule_tables = table(conn, "scheduled_agent_tasks", &schedule_columns)?
        && table(
            conn,
            "scheduled_agent_occurrences",
            &[
                "schedule_id",
                "schedule_revision",
                "scheduled_for",
                "task_id",
                "trigger_message_id",
                "created_at",
            ],
        )?
        && named_objects(
            conn,
            &[
                ("index", "scheduled_agent_tasks_due"),
                ("index", "scheduled_agent_occurrences_hourly"),
                ("index", "collaboration_messages_task_created"),
                ("index", "execution_attempt_task_state"),
            ],
        )?;
    let schedule_marker = object(conn, "table", "scheduled_agent_tasks")?
        || object(conn, "table", "scheduled_agent_occurrences")?
        || object(conn, "index", "scheduled_agent_tasks_due")?
        || object(conn, "index", "scheduled_agent_occurrences_hourly")?
        || object(conn, "index", "collaboration_messages_task_created")?
        || object(conn, "index", "execution_attempt_task_state")?;
    let webhook_tables = table(
        conn,
        "inbound_webhooks",
        &[
            "id",
            "name",
            "room_id",
            "agent_id",
            "owner_user_id",
            "authorization_token_id",
            "secret_ciphertext",
            "enabled",
            "revision",
            "created_at",
        ],
    )? && table(
        conn,
        "inbound_webhook_events",
        &[
            "webhook_id",
            "event_digest",
            "body_digest",
            "message_id",
            "task_id",
            "accepted_at",
        ],
    )? && table(
        conn,
        "inbound_webhook_tasks",
        &[
            "task_id",
            "webhook_id",
            "authorization_token_id",
            "webhook_revision",
        ],
    )? && named_objects(conn, &[("index", "inbound_webhook_events_rate")])?;
    let webhook_marker = object(conn, "table", "inbound_webhooks")?
        || object(conn, "table", "inbound_webhook_events")?
        || object(conn, "table", "inbound_webhook_tasks")?
        || object(conn, "index", "inbound_webhook_events_rate")?;

    let runner_ledger = object(conn, "table", "runner_lease_ledger")?
        && object(conn, "trigger", "runner_lease_state_transition")?;

    let rich_blocks_col = has_column(conn, "collaboration_messages", "rich_blocks_json")?;
    let remote_desktop_tables = table(
        conn,
        "remote_desktop_nodes",
        &[
            "id",
            "label",
            "state",
            "approved_by",
            "approved_at",
            "revoked_by",
            "revoked_at",
            "revision",
        ],
    )? && table(
        conn,
        "remote_desktop_sessions",
        &[
            "id",
            "task_id",
            "node_id",
            "requester_user_id",
            "state",
            "requested_at",
            "expires_at",
            "approved_by",
            "approved_at",
            "revoked_by",
            "revoked_at",
            "revision",
        ],
    )? && table(
        conn,
        "remote_desktop_control_grants",
        &[
            "id",
            "session_id",
            "task_id",
            "granted_by",
            "granted_at",
            "expires_at",
            "revoked_by",
            "revoked_at",
            "revision",
        ],
    )? && named_objects(
        conn,
        &[
            ("index", "remote_desktop_nodes_state"),
            ("index", "remote_desktop_sessions_requester"),
            ("index", "remote_desktop_sessions_node"),
            ("index", "remote_desktop_sessions_task"),
            ("index", "remote_desktop_control_grants_active"),
            ("trigger", "remote_desktop_session_task_immutable"),
            ("trigger", "remote_desktop_control_grant_identity_immutable"),
        ],
    )?;
    let node_cert_tables =
        table(
            conn,
            "approved_node_certificates",
            &[
                "node_id",
                "sha256_fingerprint",
                "state",
                "revision",
                "updated_by",
                "updated_at",
                "revoked_by",
                "revoked_at",
            ],
        )? && named_objects(conn, &[("index", "approved_node_certificates_state")])?;
    let remote_artifact_tables = table(
        conn,
        "remote_artifact_grants",
        &[
            "transfer_id",
            "source_node_id",
            "source_task_id",
            "destination_node_id",
            "destination_task_id",
            "destination_agent_id",
            "destination_created_by",
            "destination_token_id",
            "sha256",
            "size_bytes",
            "source_pin_revision",
            "destination_pin_revision",
            "granted_by",
            "created_at",
        ],
    )? && table(
        conn,
        "remote_artifact_receipts",
        &[
            "transfer_id",
            "sha256",
            "size_bytes",
            "received_by",
            "received_at",
        ],
    )? && named_objects(
        conn,
        &[
            ("index", "remote_artifact_grants_destination"),
            ("trigger", "remote_artifact_grant_immutable_update"),
            ("trigger", "remote_artifact_grant_immutable_delete"),
            ("trigger", "remote_artifact_receipt_immutable_update"),
            ("trigger", "remote_artifact_receipt_immutable_delete"),
        ],
    )?;

    let compatible = match version {
        36 => {
            result
                && !chat_marker
                && !delegation_marker
                && !task_questions
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        37 => {
            result
                && chat
                && !delegation_marker
                && !task_questions
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        38 => {
            result
                && chat
                && delegation
                && !task_questions
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        40 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        41 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        42 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && !mail_message_sources
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        43 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && !skills_marker
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        47 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && !schedule_marker
                && !webhook_marker
                && !runner_ledger
        }
        48 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && !webhook_marker
                && !runner_ledger
        }
        49 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && webhook_tables
                && !runner_ledger
        }
        50 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && webhook_tables
                && runner_ledger
                && !rich_blocks_col
        }
        51 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && webhook_tables
                && runner_ledger
                && rich_blocks_col
                && !remote_desktop_tables
        }
        52 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && webhook_tables
                && runner_ledger
                && rich_blocks_col
                && remote_desktop_tables
                && !node_cert_tables
        }
        53 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && webhook_tables
                && runner_ledger
                && rich_blocks_col
                && remote_desktop_tables
                && node_cert_tables
                && !remote_artifact_tables
        }
        54..=66 => {
            result
                && chat
                && delegation
                && task_questions
                && mail
                && mail_reservations
                && mail_task_revision
                && mail_message_sources
                && skills
                && schedule_tables
                && webhook_tables
                && runner_ledger
                && rich_blocks_col
                && remote_desktop_tables
                && node_cert_tables
                && remote_artifact_tables
                && (version < 56
                    || table(
                        conn,
                        "sandbox_node_bindings",
                        &["target_kind", "target_id", "node_id"],
                    )?)
                && (version < 57 || table(conn, "ui_documents", &["key", "document"])?)
                && (version < 58
                    || table(
                        conn,
                        "agent_account_rules",
                        &[
                            "agent_id",
                            "profile_id",
                            "allowed",
                            "weekly_tokens",
                            "max_account_percent",
                        ],
                    )?)
                && (version < 59 || has_column(conn, "tasks", "from_person")?)
                && (version < 60 || has_column(conn, "sessions", "number")?)
                && (version < 61
                    || table(
                        conn,
                        "removed_agents",
                        &["agent_id", "removed_at", "removed_by"],
                    )?)
                && (version < 62
                    || table(
                        conn,
                        "trusted_devices",
                        &["hash", "user_id", "created_at", "last_used_at"],
                    )?)
                && (version < 63 || table(conn, "user_profile_access", &["user_id", "profile_id"])?)
                && (version < 64
                    || table(
                        conn,
                        "letta_servers",
                        &["id", "name", "base_url", "api_key_encrypted", "created_at"],
                    )? && table(
                        conn,
                        "letta_links",
                        &["server_id", "subject_kind", "subject_id", "access"],
                    )?)
                && (version < 66 || has_column(conn, "scheduled_agent_tasks", "proactive_level")?)
                && (version < 65
                    || table(
                        conn,
                        "plugins",
                        &[
                            "id",
                            "name",
                            "provider",
                            "source",
                            "note",
                            "enabled",
                            "created_at",
                        ],
                    )? && table(
                        conn,
                        "plugin_links",
                        &["plugin_id", "subject_kind", "subject_id"],
                    )?)
        }
        _ => true,
    };
    if compatible {
        Ok(())
    } else {
        Err(Error::MigrationCompatibility)
    }
}

fn private_dir(path: &Path) -> Result<()> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && !metadata.file_type().is_dir()
    {
        return Err(Error::Storage);
    }
    fs::create_dir_all(path).map_err(storage)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(storage)?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
    key: std::sync::Arc<botbook_auth::crypto::VaultKey>,
    lifecycle: lifecycle::Lifecycle,
    diagnostics: diagnostics::Diagnostics,
}
impl Store {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        if !root.is_absolute() {
            return Err(Error::InvalidInput);
        }
        private_dir(root)?;
        private_dir(&root.join("organizations"))?;
        Ok(Self {
            root: root.to_path_buf(),
            key: keystore::load(root)?,
            lifecycle: lifecycle::Lifecycle::default(),
            diagnostics: diagnostics::Diagnostics::new(root.to_path_buf()),
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn api_operation(&self) -> Result<lifecycle::ApiOperation> {
        self.lifecycle.reserve()
    }
    /// Call before signalling workers; retain the daemon lock until pending API work is zero.
    pub fn close_api(&self) -> Result<()> {
        self.lifecycle.close()
    }
    pub fn pending_api_operations(&self) -> Result<usize> {
        self.lifecycle.pending()
    }
    pub fn open(&self, id: Uuid) -> Result<OrgStore> {
        let path = self
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        if !path.is_file() {
            return Err(Error::NotFound);
        }
        OrgStore::open(path, self.key.clone())
    }
    /// Trusted local bootstrap, never exposed as a remotely callable setup endpoint.
    pub fn bootstrap(
        &self,
        name: &str,
        username: &str,
        password: &Secret,
    ) -> Result<(Uuid, Secret)> {
        if name.trim().is_empty()
            || username.trim().is_empty()
            || name.len() > 200
            || username.len() > 200
        {
            return Err(Error::InvalidInput);
        }
        let hash = hash_password(password)?;
        let id = Uuid::new_v4();
        let path = self.root.join("organizations").join(id.to_string());
        private_dir(&path)?;
        let mut org = OrgStore::open(path.join("store.sqlite"), self.key.clone())?;
        let tx = org
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        tx.execute(
            "INSERT INTO organization VALUES (?1,?2)",
            params![id.to_string(), name],
        )
        .map_err(storage)?;
        let user = Uuid::new_v4();
        tx.execute(
            "INSERT INTO users VALUES (?1,?2,?3,'owner')",
            params![user.to_string(), username, hash.expose()],
        )
        .map_err(storage)?;
        let profile = Uuid::new_v4();
        tx.execute(
            "INSERT INTO profiles(id,kind,subscription_opt_in,name,owner_user_id) VALUES (?1,'mock',0,'default-mock',?2)",
            params![profile.to_string(), user.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "INSERT INTO agents(id,profile_id,name,default_route_selection) VALUES (?1,?2,'lead','cost_aware')",
            params![Uuid::new_v4().to_string(), profile.to_string()],
        )
        .map_err(storage)?;
        let token = issue(&tx, user, Scope::Admin)?;
        audit(
            &tx,
            &user.to_string(),
            "organization.created",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok((id, token))
    }
}

/// How many times one task may be found `running` after a restart. The first time it is run again;
/// after that it fails, so a task which takes the daemon down cannot call a provider forever.
const MAX_INTERRUPTED_ATTEMPTS: i64 = 2;
/// Thirty seconds apart: how long an unreadable provider status is waited out.
const MAX_PROBE_DEFERRALS: i64 = 5;

fn fail_repeatedly_interrupted(tx: &Transaction<'_>) -> Result<()> {
    let tasks = tx
        .prepare("SELECT t.id FROM tasks t WHERE t.state='running' AND (SELECT COUNT(*) FROM execution_attempts a WHERE a.task_id=t.id AND a.state IN ('running','interrupted'))>=?1")
        .map_err(storage)?
        .query_map([MAX_INTERRUPTED_ATTEMPTS], |row| row.get::<_, String>(0))
        .map_err(storage)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(storage)?;
    for task in tasks {
        let task = uuid(task)?;
        bus::fail_request(tx, task)?;
        tx.execute(
            "UPDATE tasks SET state='failed',error_key='interrupted_repeatedly' WHERE id=?1 AND state='running'",
            [task.to_string()],
        )
        .map_err(storage)?;
        audit(tx, "daemon", "task.failed", &task.to_string())?;
        usage::finish(tx, task, "failed")?;
        runner_lease_ledger::revoke_active_for_task(tx, task)?;
        event(tx, task, "failed", "interrupted_repeatedly")?;
    }
    Ok(())
}

/// Idempotency keys of tasks the server creates itself; a caller's key may not take one.
const SERVER_TASK_KEYS: [&str; 5] = [
    "agent-bus:",
    "collaboration:",
    "mail:",
    "scheduled:",
    "webhook:",
];

struct StoredTaskRequest {
    id: String,
    input: String,
    shared: bool,
    approval: bool,
    execution: String,
    agent: String,
    session: Option<String>,
}
pub struct OrgStore {
    conn: Connection,
    folder: PathBuf,
    key: std::sync::Arc<botbook_auth::crypto::VaultKey>,
}

/// Internal queue handoff carrying the durable execution-attempt identity.
/// It is deliberately not serializable and is not part of the API/model task.
#[derive(Debug)]
pub struct WorkerTaskClaim {
    task: Task,
    attempt_id: Uuid,
}

impl WorkerTaskClaim {
    pub fn into_parts(self) -> (Task, Uuid) {
        (self.task, self.attempt_id)
    }

    pub fn task(&self) -> &Task {
        &self.task
    }

    pub fn attempt_id(&self) -> Uuid {
        self.attempt_id
    }
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct UserSummary {
    pub id: Uuid,
    pub username: String,
    pub role: Role,
}

impl OrgStore {
    pub fn organization(&self, actor: &Principal) -> Result<(Uuid, String)> {
        actor.read(true)?;
        let (id, name): (String, String) = self
            .conn
            .query_row("SELECT id,name FROM organization LIMIT 1", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(storage)?;
        Ok((uuid(id)?, name))
    }
    fn open(path: PathBuf, key: std::sync::Arc<botbook_auth::crypto::VaultKey>) -> Result<Self> {
        let mut conn = Connection::open(&path).map_err(storage)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(storage)?;
        }
        conn.busy_timeout(Duration::from_secs(5)).map_err(storage)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        conn.pragma_update(None, "foreign_keys", true)
            .map_err(storage)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(storage)?;
        if version > SCHEMA_VERSION {
            return Err(Error::MigrationCompatibility);
        }
        validate_migration_lineage(&conn, version)?;
        if version < SCHEMA_VERSION {
            if version < 55 {
                conn.pragma_update(None, "foreign_keys", false)
                    .map_err(storage)?;
            }
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            let current: i64 = tx
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(storage)?;
            validate_migration_lineage(&tx, current)?;
            if current == 0 {
                tx.execute_batch(include_str!("../migrations/001.sql"))
                    .map_err(storage)?;
            }
            if current < 2 {
                tx.execute_batch(include_str!("../migrations/002-identity.sql"))
                    .map_err(storage)?;
            }
            if current < 3 {
                tx.execute_batch(include_str!("../migrations/003-mfa.sql"))
                    .map_err(storage)?;
            }
            if current < 4 {
                tx.execute_batch(include_str!("../migrations/004-mechanical.sql"))
                    .map_err(storage)?;
            }
            if current < 5 {
                tx.execute_batch(include_str!("../migrations/005-profiles.sql"))
                    .map_err(storage)?;
            }
            if current < 6 {
                tx.execute_batch(include_str!("../migrations/006-sessions.sql"))
                    .map_err(storage)?;
            }
            if current < 7 {
                tx.execute_batch(include_str!("../migrations/007-telegram.sql"))
                    .map_err(storage)?;
            }
            if current < 8 {
                tx.execute_batch(include_str!("../migrations/008-telegram-delivery.sql"))
                    .map_err(storage)?;
            }
            if current < 9 {
                tx.execute_batch(include_str!("../migrations/009-profile-owners.sql"))
                    .map_err(storage)?;
            }
            if current < 10 {
                tx.execute_batch(include_str!("../migrations/010-collaboration.sql"))
                    .map_err(storage)?;
                collaboration::initialize_collaboration_snapshots(&tx)?;
            }
            if current < 11 {
                tx.execute_batch(include_str!("../migrations/011-collaboration-dispatch.sql"))
                    .map_err(storage)?;
            }
            if current < 12 {
                tx.execute_batch(include_str!("../migrations/012-manual-bridges.sql"))
                    .map_err(storage)?;
            }
            if current < 13 {
                tx.execute_batch(include_str!("../migrations/013-task-usage.sql"))
                    .map_err(storage)?;
            }
            if current < 14 {
                tx.execute_batch(include_str!("../migrations/014-openai-endpoints.sql"))
                    .map_err(storage)?;
            }
            if current < 15 {
                tx.execute_batch(include_str!("../migrations/015-task-list.sql"))
                    .map_err(storage)?;
            }
            if current < 16 {
                tx.execute_batch(include_str!(
                    "../migrations/016-local-endpoint-collaboration.sql"
                ))
                .map_err(storage)?;
            }
            if current < 17 {
                tx.execute_batch(include_str!("../migrations/017-diagnostic-forwarding.sql"))
                    .map_err(storage)?;
            }
            if current < 18 {
                tx.execute_batch(include_str!("../migrations/018-user-preferences.sql"))
                    .map_err(storage)?;
            }
            if current < 19 {
                tx.execute_batch(include_str!("../migrations/019-agent-route-snapshots.sql"))
                    .map_err(storage)?;
            }
            if current < 20 {
                tx.execute_batch(include_str!("../migrations/020-token-budgets.sql"))
                    .map_err(storage)?;
            }
            if current < 21 {
                tx.execute_batch(include_str!("../migrations/021-route-selection.sql"))
                    .map_err(storage)?;
            }
            if current < 22 {
                tx.execute_batch(include_str!("../migrations/022-acp-attempts.sql"))
                    .map_err(storage)?;
            }
            if current < 23 {
                tx.execute_batch(include_str!("../migrations/023-deferrable-least-busy.sql"))
                    .map_err(storage)?;
            }
            if current < 24 {
                tx.execute_batch(include_str!("../migrations/024-task-deferrable.sql"))
                    .map_err(storage)?;
            }
            if current < 25 {
                tx.execute_batch(include_str!("../migrations/025-inefficiency-index.sql"))
                    .map_err(storage)?;
            }
            if current < 26 {
                tx.execute_batch(include_str!("../migrations/026-profile-token-pricing.sql"))
                    .map_err(storage)?;
            }
            if current < 27 {
                tx.execute_batch(include_str!("../migrations/027-cost-aware-routing.sql"))
                    .map_err(storage)?;
            }
            if current < 28 {
                tx.execute_batch(include_str!("../migrations/028-window-wake-event.sql"))
                    .map_err(storage)?;
            }
            if current < 29 {
                tx.execute_batch(include_str!(
                    "../migrations/029-new-agent-cost-aware-default.sql"
                ))
                .map_err(storage)?;
            }
            if current < 30 {
                tx.execute_batch(include_str!(
                    "../migrations/030-collaboration-message-owner.sql"
                ))
                .map_err(storage)?;
            }
            if current < 31 {
                tx.execute_batch(include_str!("../migrations/031-agent-bus.sql"))
                    .map_err(storage)?;
            }
            if current < 32 {
                tx.execute_batch(include_str!(
                    "../migrations/032-artifact-task-transfers.sql"
                ))
                .map_err(storage)?;
            }
            if current < 33 {
                tx.execute_batch(include_str!(
                    "../migrations/033-task-result-collections.sql"
                ))
                .map_err(storage)?;
            }
            if current < 34 {
                tx.execute_batch(include_str!("../migrations/034-bus-task-continuations.sql"))
                    .map_err(storage)?;
            }
            if current < 35 {
                tx.execute_batch(include_str!("../migrations/035-departments.sql"))
                    .map_err(storage)?;
            }
            if current < 36 {
                tx.execute_batch(include_str!(
                    "../migrations/036-agent-result-schema-assignments.sql"
                ))
                .map_err(storage)?;
            }
            if current < 37 {
                tx.execute_batch(include_str!("../migrations/037-chat-questions.sql"))
                    .map_err(storage)?;
            }
            if current < 38 {
                tx.execute_batch(include_str!("../migrations/038-lead-delegation.sql"))
                    .map_err(storage)?;
            }
            if current < 39 {
                tx.execute_batch(include_str!(
                    "../migrations/039-task-chat-question-tools.sql"
                ))
                .map_err(storage)?;
            }
            if current < 40 {
                tx.execute_batch(include_str!("../migrations/040-mailbox-rules.sql"))
                    .map_err(storage)?;
            }
            if current < 41 {
                tx.execute_batch(include_str!(
                    "../migrations/041-mailbox-receipt-reservations.sql"
                ))
                .map_err(storage)?;
            }
            if current < 42 {
                tx.execute_batch(include_str!("../migrations/042-mailbox-task-revision.sql"))
                    .map_err(storage)?;
            }
            if current < 43 {
                tx.execute_batch(include_str!(
                    "../migrations/043-collaboration-mail-message-source.sql"
                ))
                .map_err(storage)?;
            }
            if current < 44 {
                tx.execute_batch(include_str!(
                    "../migrations/044-mailbox-parser-input-cap.sql"
                ))
                .map_err(storage)?;
            }
            if current < 45 {
                tx.execute_batch(include_str!(
                    "../migrations/045-agent-bus-completed-recent-index.sql"
                ))
                .map_err(storage)?;
            }
            if current < 46 {
                tx.execute_batch(include_str!(
                    "../migrations/046-execution-attempt-task-sequence.sql"
                ))
                .map_err(storage)?;
            }
            if current < 47 {
                tx.execute_batch(include_str!("../migrations/047-agent-skills.sql"))
                    .map_err(storage)?;
            }
            if current < 48 {
                tx.execute_batch(include_str!("../migrations/048-scheduled-agent-tasks.sql"))
                    .map_err(storage)?;
            }
            if current < 49 {
                tx.execute_batch(include_str!("../migrations/049-inbound-webhooks.sql"))
                    .map_err(storage)?;
            }
            if current < 50 {
                tx.execute_batch(include_str!("../migrations/050-runner-lease-ledger.sql"))
                    .map_err(storage)?;
            }
            if current < 51 {
                tx.execute_batch(include_str!(
                    "../migrations/051-rich-collaboration-message-blocks.sql"
                ))
                .map_err(storage)?;
            }
            if current < 52 {
                tx.execute_batch(include_str!(
                    "../migrations/052-remote-desktop-session-leases.sql"
                ))
                .map_err(storage)?;
            }
            if current < 53 {
                tx.execute_batch(include_str!(
                    "../migrations/053-approved-node-certificates.sql"
                ))
                .map_err(storage)?;
            }
            if current < 54 {
                tx.execute_batch(include_str!(
                    "../migrations/054-remote-artifact-handoff.sql"
                ))
                .map_err(storage)?;
            }
            if current < 55 {
                tx.execute_batch(include_str!("../migrations/055-antigravity-cli-driver.sql"))
                    .map_err(storage)?;
            }
            if current < 56 {
                tx.execute_batch(include_str!("../migrations/056-sandbox-node-bindings.sql"))
                    .map_err(storage)?;
            }
            if current < 57 {
                tx.execute_batch(include_str!("../migrations/057-ui-documents.sql"))
                    .map_err(storage)?;
                ui_documents::import_legacy(&tx, path.parent().ok_or(Error::Storage)?)?;
            }
            if current < 58 {
                tx.execute_batch(include_str!("../migrations/058-access-rules.sql"))
                    .map_err(storage)?;
            }
            if current < 59 {
                let present: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tasks') WHERE name='from_person')",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(storage)?;
                if !present {
                    tx.execute_batch(include_str!("../migrations/059-person-requests.sql"))
                        .map_err(storage)?;
                }
                tx.pragma_update(None, "user_version", 59)
                    .map_err(storage)?;
            }
            if current < 60 {
                let present: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name='number')",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(storage)?;
                if !present {
                    tx.execute_batch(include_str!("../migrations/060-session-numbers.sql"))
                        .map_err(storage)?;
                }
                tx.pragma_update(None, "user_version", 60)
                    .map_err(storage)?;
            }
            if current < 61 {
                tx.execute_batch(include_str!("../migrations/061-removed-agents.sql"))
                    .map_err(storage)?;
            }
            if current < 62 {
                tx.execute_batch(include_str!("../migrations/062-trusted-devices.sql"))
                    .map_err(storage)?;
            }
            if current < 63 {
                tx.execute_batch(include_str!("../migrations/063-user-profile-access.sql"))
                    .map_err(storage)?;
            }
            if current < 64 {
                tx.execute_batch(include_str!("../migrations/064-letta.sql"))
                    .map_err(storage)?;
            }
            if current < 65 {
                tx.execute_batch(include_str!("../migrations/065-plugins.sql"))
                    .map_err(storage)?;
            }
            if current < 66 {
                let present: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('scheduled_agent_tasks') WHERE name='proactive_level')",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(storage)?;
                if !present {
                    tx.execute_batch(include_str!("../migrations/066-agent-proactivity.sql"))
                        .map_err(storage)?;
                }
                tx.pragma_update(None, "user_version", 66)
                    .map_err(storage)?;
            }
            tx.commit().map_err(storage)?;
            if version < 55 {
                let fk_violations: i64 = conn
                    .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                        r.get(0)
                    })
                    .map_err(storage)?;
                if fk_violations != 0 {
                    return Err(Error::Storage);
                }
                conn.pragma_update(None, "foreign_keys", true)
                    .map_err(storage)?;
            }
        }
        Ok(Self {
            conn,
            key,
            folder: path.parent().ok_or(Error::Storage)?.to_path_buf(),
        })
    }
    pub fn authenticate(&self, token: &Secret) -> Result<Principal> {
        let row = self.conn.query_row("SELECT u.id,u.role,t.scope,t.id FROM tokens t JOIN users u ON u.id=t.user_id WHERE t.purpose='general' AND t.hash=?1 AND t.revoked=0 AND t.expires_at>?2", params![digest(token.expose().as_bytes()),now()?], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional().map_err(storage)?.ok_or(Error::Unauthorized)?;
        let scope = match row.2.as_str() {
            "read" => Scope::Read,
            "write" => Scope::Write,
            "admin" => Scope::Admin,
            _ => return Err(Error::Unauthorized),
        };
        Ok(Principal {
            user_id: uuid(row.0)?,
            role: row.1.parse()?,
            scope,
            token_id: uuid(row.3)?,
        })
    }
    pub fn create_user(
        &mut self,
        actor: &Principal,
        username: &str,
        password: &Secret,
        role: Role,
        scope: Scope,
    ) -> Result<Secret> {
        actor.admin()?;
        if username.trim().is_empty() || username.len() > 200 {
            return Err(Error::InvalidInput);
        }
        if role == Role::Owner {
            return Err(Error::Forbidden);
        }
        let hash = hash_password(password)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let user = Uuid::new_v4();
        tx.execute(
            "INSERT INTO users VALUES (?1,?2,?3,?4)",
            params![user.to_string(), username, hash.expose(), role.key()],
        )
        .map_err(storage)?;
        let token = issue(&tx, user, scope)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "user.created",
            &user.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(token)
    }
    pub fn list_users(&mut self, actor: &Principal) -> Result<Vec<UserSummary>> {
        actor.admin()?;
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, role FROM users ORDER BY name ASC LIMIT 200")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(storage)?;
        let mut users = Vec::new();
        for row in rows {
            let (id, username, role) = row.map_err(storage)?;
            users.push(UserSummary {
                id: uuid(id)?,
                username,
                role: role.parse()?,
            });
        }
        Ok(users)
    }
    pub fn enqueue(
        &mut self,
        actor: &Principal,
        input: &str,
        shared: bool,
        approval: bool,
        key: &str,
    ) -> Result<Task> {
        self.enqueue_request(
            actor,
            &EnqueueRequest {
                input,
                shared,
                approval,
                key,
                execution: &Execution::Mock,
                agent_id: None,
                session_id: None,
                channel_id: None,
            },
        )
    }
    pub fn enqueue_request(
        &mut self,
        actor: &Principal,
        request: &EnqueueRequest<'_>,
    ) -> Result<Task> {
        self.enqueue_request_with_deferrable(actor, request, false)
    }
    pub fn enqueue_request_with_deferrable(
        &mut self,
        actor: &Principal,
        request: &EnqueueRequest<'_>,
        deferrable: bool,
    ) -> Result<Task> {
        self.enqueue_task(actor, request, deferrable, false)
    }
    /// For the API routes on which a signed-in person writes the task themself. The model is
    /// told to treat that input as a request; input from every other path stays untrusted.
    pub fn enqueue_from_person(
        &mut self,
        actor: &Principal,
        request: &EnqueueRequest<'_>,
        deferrable: bool,
    ) -> Result<Task> {
        self.enqueue_task(actor, request, deferrable, request.channel_id.is_none())
    }
    /// Whether a person wrote this task's input.
    pub fn task_from_person(&self, task: Uuid) -> Result<bool> {
        self.conn
            .query_row(
                "SELECT from_person FROM tasks WHERE id=?1",
                [task.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)
    }
    fn enqueue_task(
        &mut self,
        actor: &Principal,
        request: &EnqueueRequest<'_>,
        deferrable: bool,
        from_person: bool,
    ) -> Result<Task> {
        let EnqueueRequest {
            input,
            shared,
            approval,
            key,
            execution,
            agent_id,
            session_id,
            channel_id,
        } = *request;
        let execution = serde_json::to_string(execution).map_err(storage)?;
        actor.write()?;
        if input.is_empty()
            || input.len() > 32768
            || key.is_empty()
            || key.len() > 200
            || SERVER_TASK_KEYS
                .iter()
                .any(|prefix| key.starts_with(prefix))
        {
            return Err(Error::InvalidInput);
        }
        if shared && session_id.is_none() {
            actor.admin()?;
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        if let Some(channel) = channel_id {
            let permitted:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM telegram_channels c JOIN tokens t ON t.id=c.service_token_id JOIN users u ON u.id=t.user_id WHERE c.id=?1 AND c.enabled=1 AND c.session_id=?2 AND c.service_user_id=?3 AND t.id=?4 AND t.revoked=0 AND t.expires_at>?5 AND u.role='member' AND t.scope='write')",params![channel.to_string(),session_id.map(|id|id.to_string()),actor.user_id.to_string(),actor.token_id.to_string(),now()?],|r|r.get(0)).map_err(storage)?;
            if !permitted {
                return Err(Error::Forbidden);
            }
        }
        let mut summary = String::new();
        let mut revision = None;
        let (agent_id, profile_id, shared) = if let Some(session) = session_id {
            let (bound, shared, context, version): (String, bool, String, i64) = tx
                .query_row(
                    "SELECT agent_id,shared,summary,revision FROM sessions WHERE id=?1",
                    [session.to_string()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(storage)?
                .ok_or(Error::NotFound)?;
            actor.read(shared)?;
            sessions::authorize_session(&tx, actor, session)?;
            let bound = uuid(bound)?;
            if agent_id.is_some_and(|requested| requested != bound) {
                return Err(Error::InvalidInput);
            }
            let (agent, profile) = profiles::resolve_agent(&tx, Some(bound))?;
            summary = context;
            revision = Some(version + 1);
            (agent, profile, shared)
        } else {
            let (agent, profile) = profiles::resolve_agent(&tx, agent_id)?;
            (agent, profile, shared)
        };
        let old=tx.query_row("SELECT id,input,shared,requires_approval,execution,agent_id,session_id,is_deferrable FROM tasks WHERE created_by=?1 AND idempotency_key=?2",params![actor.user_id.to_string(),key],|r|Ok((StoredTaskRequest{id:r.get(0)?,input:r.get(1)?,shared:r.get(2)?,approval:r.get(3)?,execution:r.get(4)?,agent:r.get(5)?,session:r.get(6)?},r.get::<_,bool>(7)?))).optional().map_err(storage)?;
        if let Some(old) = old {
            let (old, old_deferrable) = old;
            if old.input != input
                || old.shared != shared
                || old.approval != approval
                || old.execution != execution
                || old.agent != agent_id.to_string()
                || old.session != session_id.map(|id| id.to_string())
                || old_deferrable != deferrable
            {
                return Err(Error::Conflict);
            }
            let id = uuid(old.id)?;
            drop(tx);
            return self.task(actor, id);
        }
        if !matches!(request.execution, Execution::Mechanical { .. }) {
            profiles::authorize_profile_use(&tx, actor.user_id, profile_id)?;
            access_rules::require_agent(&tx, actor.user_id, agent_id)?;
        }
        let route_snapshot = if matches!(request.execution, Execution::Mechanical { .. }) {
            botbook_core::routing::AgentRouteConfig::default()
        } else {
            let agent = agent_id;
            routes::snapshot_for_agent(&tx, agent)?
        };
        let route_index = route_snapshot
            .links
            .iter()
            .position(|link| link.mode != botbook_core::routing::LinkMode::Never)
            .unwrap_or(0);
        let route_approval = route_snapshot
            .links
            .get(route_index)
            .is_some_and(|link| link.mode == botbook_core::routing::LinkMode::Ask);
        let route_snapshot = serde_json::to_string(&route_snapshot).map_err(storage)?;
        let id = Uuid::new_v4();
        let state = if approval || route_approval {
            "awaiting_approval"
        } else {
            "queued"
        };
        let created_at = now()?;
        tx.execute("INSERT INTO tasks(id,input,state,shared,created_by,idempotency_key,created_at,requires_approval,execution,agent_id,profile_id,session_id,context_summary,context_revision,enqueue_seq,route_snapshot,route_index,is_deferrable,from_person) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,(SELECT COALESCE(MAX(enqueue_seq),0)+1 FROM tasks),?15,?16,?17,?18)",params![id.to_string(),input,state,shared,actor.user_id.to_string(),key,created_at,approval,execution,agent_id.to_string(),profile_id.to_string(),session_id.map(|id|id.to_string()),summary,revision,route_snapshot,route_index as i64,deferrable,from_person]).map_err(storage)?;
        skills::snapshot_for_task(&tx, id, agent_id, created_at)?;
        collaboration::freeze_organization_context(&tx, id)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "task.created",
            &id.to_string(),
        )?;
        if let Some(session) = session_id {
            tx.execute("INSERT INTO session_messages(session_id,task_id,role,content) VALUES (?1,?2,'user',?3)",params![session.to_string(),id.to_string(),input]).map_err(storage)?;
            tx.execute(
                "UPDATE sessions SET revision=revision+1 WHERE id=?1",
                [session.to_string()],
            )
            .map_err(storage)?;
            audit(
                &tx,
                &actor.user_id.to_string(),
                "session.message_added",
                &session.to_string(),
            )?;
        }
        event(&tx, id, state, "")?;
        tx.commit().map_err(storage)?;
        self.task(actor, id)
    }
    pub fn task(&self, actor: &Principal, id: Uuid) -> Result<Task> {
        let (input,state,output,shared,execution,error,agent,profile,session,deferrable)=self.conn.query_row("SELECT input,CASE WHEN EXISTS(SELECT 1 FROM agent_bus_suspensions s JOIN agent_bus_requests b ON b.id=s.request_id WHERE s.task_id=tasks.id AND b.state IN ('awaiting_approval','queued','delivering')) THEN 'waiting_bus' WHEN EXISTS(SELECT 1 FROM task_chat_question_suspensions s WHERE s.task_id=tasks.id) THEN 'waiting_question' ELSE state END,output,shared,execution,error_key,agent_id,profile_id,session_id,is_deferrable FROM tasks WHERE id=?1",[id.to_string()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,bool>(3)?,r.get::<_,String>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?,r.get::<_,Option<String>>(8)?,r.get::<_,bool>(9)?))).optional().map_err(storage)?.ok_or(Error::NotFound)?;
        let task = Task {
            id,
            input,
            state,
            output,
            shared,
            execution: serde_json::from_str(&execution).map_err(storage)?,
            error,
            agent_id: uuid(agent)?,
            profile_id: uuid(profile)?,
            session_id: session.map(uuid).transpose()?,
            deferrable,
        };
        actor.read(task.shared)?;
        if let Some(session) = task.session_id {
            sessions::authorize_session(&self.conn, actor, session)?;
        }
        self.authorize_collaboration_task_read(actor, id)?;
        Ok(task)
    }
    pub fn events(&self, actor: &Principal, task: Uuid, after: i64) -> Result<Vec<Event>> {
        self.task(actor, task)?;
        let mut statement = self
            .conn
            .prepare(
                "SELECT id,kind,data FROM events WHERE task_id=?1 AND id>?2 ORDER BY id LIMIT 100",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![task.to_string(), after], |r| {
                Ok(Event {
                    id: r.get(0)?,
                    task_id: task,
                    kind: r.get(1)?,
                    data: r.get(2)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)
    }
    pub fn approve(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let changed = tx
            .execute(
                "UPDATE tasks SET state='queued' WHERE id=?1 AND state='awaiting_approval'",
                [id.to_string()],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(Error::Conflict);
        }
        bus::on_approval(&tx, id)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "task.approved",
            &id.to_string(),
        )?;
        event(&tx, id, "queued", "")?;
        tx.commit().map_err(storage)
    }
    /// Called once by the single daemon after acquiring its exclusive process lock.
    pub fn recover(&mut self) -> Result<usize> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        fail_repeatedly_interrupted(&tx)?;
        let n = tx
            .execute("UPDATE tasks SET state='queued' WHERE state='running'", [])
            .map_err(storage)?;
        bus::recover(&tx)?;
        usage::recover(&tx)?;
        runner_lease_ledger::recover(&tx)?;
        if n > 0 {
            audit(&tx, "daemon", "queue.recovered", &n.to_string())?;
        }
        tx.commit().map_err(storage)?;
        Ok(n)
    }
    /// Compatibility task-only claim. Daemon workers should use
    /// `claim_for_worker` to retain the private attempt identity.
    pub fn claim(&mut self) -> Result<Option<Task>> {
        self.claim_for_worker()
            .map(|claim| claim.map(|claim| claim.task))
    }

    /// Claim work with its non-serialized execution-attempt identity for the
    /// internal daemon worker. The attempt is created in the same transaction.
    pub fn claim_for_worker(&mut self) -> Result<Option<WorkerTaskClaim>> {
        let mut selected = None;
        let claimed = self.claim_next(&mut selected);
        if let (Err(error), Some(task)) = (&claimed, selected)
            && !error.stops_server()
        {
            // The failed claim rolled back. Postpone that task so it cannot hold up the queue.
            log_skipped_row("task", &task, error);
            self.postpone_failed_claim(&task)?;
        }
        claimed
    }
    fn postpone_failed_claim(&mut self, task: &str) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        tx.execute(
            "UPDATE tasks SET not_before=?1 WHERE id=?2 AND state='queued'",
            params![now()?.saturating_add(60), task],
        )
        .map_err(storage)?;
        audit(&tx, "daemon", "task.claim_failed", task)?;
        tx.commit().map_err(storage)
    }
    fn claim_next(&mut self, selected: &mut Option<String>) -> Result<Option<WorkerTaskClaim>> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        bus::expire_pending(&tx, now()?)?;
        let clock = now()?;
        chat_questions::wake_expired_task_questions(&tx, clock)?;
        let row=tx.query_row("SELECT t.id,t.input,t.shared,t.execution,t.agent_id,t.profile_id,t.session_id,t.route_snapshot,t.route_selection_applied,t.is_deferrable,t.wake_reason FROM tasks t WHERE t.state='queued' AND t.not_before<=?1 AND NOT EXISTS(SELECT 1 FROM agent_bus_suspensions s JOIN agent_bus_requests b ON b.id=s.request_id WHERE s.task_id=t.id AND b.state IN ('awaiting_approval','queued','delivering')) AND NOT EXISTS(SELECT 1 FROM task_chat_question_suspensions s WHERE s.task_id=t.id) AND (NOT EXISTS(SELECT 1 FROM collaboration_dispatch d WHERE d.task_id=t.id) OR EXISTS(SELECT 1 FROM collaboration_message_owners o WHERE o.task_id=t.id)) AND (t.session_id IS NULL OR NOT EXISTS(SELECT 1 FROM tasks earlier WHERE earlier.session_id=t.session_id AND earlier.enqueue_seq<t.enqueue_seq AND earlier.state IN ('awaiting_approval','queued','running'))) ORDER BY t.enqueue_seq LIMIT 1",[clock],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,bool>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,Option<String>>(6)?,r.get::<_,String>(7)?,r.get::<_,bool>(8)?,r.get::<_,bool>(9)?,r.get::<_,String>(10)?))).optional().map_err(storage)?;
        let Some((
            id,
            input,
            shared,
            execution,
            agent,
            profile,
            session,
            route_snapshot,
            selection_applied,
            deferrable,
            wake_reason,
        )) = row
        else {
            tx.commit().map_err(storage)?;
            return Ok(None);
        };
        *selected = Some(id.clone());
        let id = uuid(id)?;
        let route: botbook_core::routing::AgentRouteConfig =
            serde_json::from_str(&route_snapshot).map_err(storage)?;
        let primary_profile = uuid(profile.clone())?;
        if !profiles::agent_is_active(&tx, uuid(agent.clone())?)? {
            bus::fail_request(&tx, id)?;
            tx.execute(
                "UPDATE tasks SET state='failed',error_key='agent_removed' WHERE id=?1 AND state='queued'",
                [id.to_string()],
            )
            .map_err(storage)?;
            audit(&tx, "daemon", "task.agent_removed", &id.to_string())?;
            event(&tx, id, "failed", "agent_removed")?;
            tx.commit().map_err(storage)?;
            return Ok(None);
        }
        let selection = if deferrable {
            botbook_core::routing::RouteSelection::LeastBusy
        } else {
            route.selection
        };
        let execution: Execution = serde_json::from_str(&execution).map_err(storage)?;
        // Selection ranks only the accounts this task may use now. When there is none, the gate
        // below decides between waiting and refusing.
        let ranked = if matches!(execution, Execution::Mechanical { .. }) {
            route.clone()
        } else {
            access_rules::usable_route(&tx, id, &route)?
        };
        let usable = |link: &botbook_core::routing::ChainLink| {
            link.mode != botbook_core::routing::LinkMode::Never
        };
        let (chosen, attempted): (i64, bool) = tx
            .query_row(
                "SELECT route_index,EXISTS(SELECT 1 FROM execution_attempts WHERE task_id=?1) FROM tasks WHERE id=?1",
                [id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(storage)?;
        let chosen_usable = ranked.links.is_empty()
            || usize::try_from(chosen)
                .ok()
                .and_then(|index| ranked.links.get(index))
                .is_some_and(usable);
        // A choice made before the first run is made again once that account cannot be used.
        let selection_applied = (route.links.iter().any(usable)
            && !ranked.links.iter().any(usable))
            || (selection_applied && (attempted || chosen_usable));
        if selection == botbook_core::routing::RouteSelection::LeastUsed && !selection_applied {
            let index = routes::least_used_route_index(&tx, &ranked)?.unwrap_or(0);
            let chosen = route.links.get(index);
            let needs_approval =
                chosen.is_some_and(|link| link.mode == botbook_core::routing::LinkMode::Ask);
            if needs_approval {
                tx.execute(
                    "UPDATE tasks SET route_index=?1,route_selection_applied=1,state='awaiting_approval' WHERE id=?2 AND state='queued'",
                    params![i64::try_from(index).map_err(storage)?, id.to_string()],
                )
                .map_err(storage)?;
                audit(
                    &tx,
                    "daemon",
                    "task.route_approval_requested",
                    &id.to_string(),
                )?;
                event(&tx, id, "awaiting_approval", "route_selection")?;
                tx.commit().map_err(storage)?;
                return Ok(None);
            }
            tx.execute(
                "UPDATE tasks SET route_index=?1,route_selection_applied=1 WHERE id=?2 AND state='queued'",
                params![i64::try_from(index).map_err(storage)?, id.to_string()],
            )
            .map_err(storage)?;
        }
        if selection == botbook_core::routing::RouteSelection::LeastBusy && !selection_applied {
            match routes::least_busy_route_index(&tx, &ranked, primary_profile)? {
                routes::LeastBusyChoice::Ready(index) => {
                    let needs_approval = route
                        .links
                        .get(index)
                        .is_some_and(|link| link.mode == botbook_core::routing::LinkMode::Ask);
                    if needs_approval {
                        tx.execute(
                            "UPDATE tasks SET route_index=?1,route_selection_applied=1,least_busy_deferrals=0,state='awaiting_approval' WHERE id=?2 AND state='queued'",
                            params![i64::try_from(index).map_err(storage)?, id.to_string()],
                        )
                        .map_err(storage)?;
                        audit(
                            &tx,
                            "daemon",
                            "task.route_approval_requested",
                            &id.to_string(),
                        )?;
                        event(&tx, id, "awaiting_approval", "route_selection")?;
                        tx.commit().map_err(storage)?;
                        return Ok(None);
                    }
                    tx.execute(
                        "UPDATE tasks SET route_index=?1,route_selection_applied=1,least_busy_deferrals=0 WHERE id=?2 AND state='queued'",
                        params![i64::try_from(index).map_err(storage)?, id.to_string()],
                    )
                    .map_err(storage)?;
                }
                routes::LeastBusyChoice::Busy => {
                    let previous: i64 = tx
                        .query_row(
                            "SELECT least_busy_deferrals FROM tasks WHERE id=?1",
                            [id.to_string()],
                            |row| row.get(0),
                        )
                        .map_err(storage)?;
                    let deferrals = previous.saturating_add(1);
                    let delay = (1_i64 << (previous.min(5) as u32)).min(30);
                    tx.execute(
                        "UPDATE tasks SET not_before=?1,least_busy_deferrals=?2 WHERE id=?3 AND state='queued'",
                        params![now()?.saturating_add(delay), deferrals, id.to_string()],
                    )
                    .map_err(storage)?;
                    // Exponential retry is capped at 30 seconds. Record only the first deferral
                    // and powers of two afterwards to avoid unbounded audit/event churn.
                    if deferrals == 1
                        || u64::try_from(deferrals).is_ok_and(|value| value.is_power_of_two())
                    {
                        audit(&tx, "daemon", "task.least_busy_deferred", &id.to_string())?;
                        event(&tx, id, "waiting", "least_busy_profile_active")?;
                    }
                    tx.commit().map_err(storage)?;
                    return Ok(None);
                }
                routes::LeastBusyChoice::NoCandidate => {
                    bus::fail_request(&tx, id)?;
                    tx.execute(
                        "UPDATE tasks SET state='failed',error_key='route_unavailable' WHERE id=?1 AND state='queued'",
                        [id.to_string()],
                    )
                    .map_err(storage)?;
                    audit(&tx, "daemon", "task.route_unavailable", &id.to_string())?;
                    event(&tx, id, "failed", "route_unavailable")?;
                    tx.commit().map_err(storage)?;
                    return Ok(None);
                }
            }
        }
        if selection == botbook_core::routing::RouteSelection::CostAware && !selection_applied {
            let choice = routes::cost_aware_route_index(&tx, uuid(agent.clone())?, &ranked)?;
            let (index, reason) = match choice {
                routes::CostAwareChoice::Ranked(index) => (index, None),
                routes::CostAwareChoice::Manual(index, reason) => (index, Some(reason)),
            };
            if let Some(reason) = reason {
                audit(&tx, "daemon", "task.route_cost_unranked", &id.to_string())?;
                event(&tx, id, "route_selection_unranked", reason)?;
            }
            let needs_approval = route
                .links
                .get(index)
                .is_some_and(|link| link.mode == botbook_core::routing::LinkMode::Ask);
            if needs_approval {
                tx.execute(
                    "UPDATE tasks SET route_index=?1,route_selection_applied=1,state='awaiting_approval' WHERE id=?2 AND state='queued'",
                    params![i64::try_from(index).map_err(storage)?, id.to_string()],
                )
                .map_err(storage)?;
                audit(
                    &tx,
                    "daemon",
                    "task.route_approval_requested",
                    &id.to_string(),
                )?;
                event(&tx, id, "awaiting_approval", "route_selection")?;
                tx.commit().map_err(storage)?;
                return Ok(None);
            }
            tx.execute(
                "UPDATE tasks SET route_index=?1,route_selection_applied=1 WHERE id=?2 AND state='queued'",
                params![i64::try_from(index).map_err(storage)?, id.to_string()],
            )
            .map_err(storage)?;
        }
        if !matches!(execution, Execution::Mechanical { .. }) {
            match access_rules::gate(&tx, id, uuid(agent.clone())?, primary_profile, &route)? {
                access_rules::Gate::Run => {}
                access_rules::Gate::Switch(index, needs_approval) => {
                    tx.execute(
                        "UPDATE tasks SET route_index=?1,state=?2 WHERE id=?3 AND state='queued'",
                        params![
                            i64::try_from(index).map_err(storage)?,
                            if needs_approval {
                                "awaiting_approval"
                            } else {
                                "queued"
                            },
                            id.to_string()
                        ],
                    )
                    .map_err(storage)?;
                    audit(&tx, "daemon", "task.access_fallback", &id.to_string())?;
                    event(
                        &tx,
                        id,
                        if needs_approval {
                            "awaiting_approval"
                        } else {
                            "waiting"
                        },
                        "usage_rule_switched_account",
                    )?;
                    tx.commit().map_err(storage)?;
                    return Ok(None);
                }
                access_rules::Gate::Wait => {
                    tx.execute(
                        "UPDATE tasks SET not_before=?1 WHERE id=?2 AND state='queued'",
                        params![clock.saturating_add(300), id.to_string()],
                    )
                    .map_err(storage)?;
                    let repeated: bool = tx
                        .query_row(
                            "SELECT COALESCE((SELECT data='usage_limit_reached' FROM events WHERE task_id=?1 ORDER BY rowid DESC LIMIT 1),0)",
                            [id.to_string()],
                            |r| r.get(0),
                        )
                        .map_err(storage)?;
                    if !repeated {
                        audit(&tx, "daemon", "task.usage_limited", &id.to_string())?;
                        event(&tx, id, "waiting", "usage_limit_reached")?;
                    }
                    tx.commit().map_err(storage)?;
                    return Ok(None);
                }
                access_rules::Gate::Forbidden => {
                    bus::fail_request(&tx, id)?;
                    tx.execute(
                        "UPDATE tasks SET state='failed',error_key='access_not_allowed' WHERE id=?1 AND state='queued'",
                        [id.to_string()],
                    )
                    .map_err(storage)?;
                    audit(&tx, "daemon", "task.access_not_allowed", &id.to_string())?;
                    event(&tx, id, "failed", "access_not_allowed")?;
                    tx.commit().map_err(storage)?;
                    return Ok(None);
                }
            }
        }
        let task = Task {
            id,
            input,
            shared,
            state: "running".into(),
            output: None,
            execution,
            error: None,
            agent_id: uuid(agent)?,
            profile_id: uuid(profile)?,
            session_id: session.map(uuid).transpose()?,
            deferrable,
        };
        bus::on_claim(&tx, id)?;
        tx.execute(
            "UPDATE tasks SET state='running',wake_reason='' WHERE id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        audit(&tx, "daemon", "task.started", &id.to_string())?;
        if wake_reason == "utc_hour_window" {
            event(&tx, id, "route_window_opened", "utc_hour_window")?;
        }
        event(&tx, id, "running", "")?;
        sessions::capture(&tx, id)?;
        collaboration::freeze_organization_context(&tx, id)?;
        let (candidate_profile, _, _) = routes::current_candidate(&tx, id)?;
        let attempt_id = usage::start(&tx, id, candidate_profile)?;
        tx.commit().map_err(storage)?;
        Ok(Some(WorkerTaskClaim { task, attempt_id }))
    }
    /// Fail closed if an internal worker context no longer names the active
    /// attempt for a running task. This is consistency validation, not actor auth.
    pub fn validate_worker_attempt(&self, task_id: Uuid, attempt_id: Uuid) -> Result<()> {
        let current: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM tasks t JOIN execution_attempts a ON a.task_id=t.id
                    WHERE t.id=?1 AND t.state='running' AND a.id=?2 AND a.state='running'
                )",
                params![task_id.to_string(), attempt_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if current {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }

    pub fn complete(&mut self, task: Uuid, output: &str) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if matches!(
            bus::complete_response(&tx, task, output)?,
            bus::ResponseCompletion::Expired
        ) {
            if tx
                .execute(
                    "UPDATE tasks SET state='failed',error_key='agent_bus_expired' WHERE id=?1 AND state='running'",
                    [task.to_string()],
                )
                .map_err(storage)?
                != 1
            {
                return Err(Error::Conflict);
            }
            audit(&tx, "daemon", "task.failed", &task.to_string())?;
            audit(
                &tx,
                "daemon",
                "agent_bus.request_expired",
                &task.to_string(),
            )?;
            usage::finish(&tx, task, "failed")?;
            runner_lease_ledger::revoke_active_for_task(&tx, task)?;
            event(&tx, task, "failed", "agent_bus_expired")?;
            tx.commit().map_err(storage)?;
            return Ok(());
        }
        if tx
            .execute(
                "UPDATE tasks SET state='completed',output=?1 WHERE id=?2 AND state='running'",
                params![output, task.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::Conflict);
        }
        audit(&tx, "daemon", "task.completed", &task.to_string())?;
        usage::finish(&tx, task, "completed")?;
        runner_lease_ledger::revoke_active_for_task(&tx, task)?;
        tx.execute("INSERT INTO session_messages(session_id,task_id,role,content) SELECT session_id,id,'assistant',?1 FROM tasks WHERE id=?2 AND session_id IS NOT NULL",params![output,task.to_string()]).map_err(storage)?;
        tx.execute("UPDATE sessions SET revision=revision+1 WHERE id=(SELECT session_id FROM tasks WHERE id=?1)",[task.to_string()]).map_err(storage)?;
        event(&tx, task, "answer", output)?;
        event(&tx, task, "completed", "")?;
        tx.commit().map_err(storage)
    }
    /// A profile undergoing login cannot execute a queued model task concurrently.
    pub fn defer_busy_profile(&mut self, task: Uuid) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if tx
            .execute(
                "UPDATE tasks SET state='queued',not_before=?1 WHERE id=?2 AND state='running'",
                params![now()? + 5, task.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::Conflict);
        }
        audit(&tx, "daemon", "task.profile_busy", &task.to_string())?;
        usage::finish(&tx, task, "deferred")?;
        runner_lease_ledger::revoke_active_for_task(&tx, task)?;
        event(&tx, task, "waiting", "profile_busy")?;
        tx.commit().map_err(storage)
    }
    /// Keep a route with no currently eligible profile queued for a later recheck.
    pub fn defer_unavailable_route(&mut self, task: Uuid) -> Result<()> {
        self.defer_unavailable_route_until(task, now()?.saturating_add(30))
    }
    /// Defers a task whose profile status could not be read. `false`, without deferring, once that
    /// has happened `MAX_PROBE_DEFERRALS` times; the caller then treats the route as unavailable.
    pub fn defer_unprobed_profile(&mut self, task: Uuid) -> Result<bool> {
        let seen: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE task_id=?1 AND data='profile_probe_failed'",
                [task.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if seen >= MAX_PROBE_DEFERRALS {
            return Ok(false);
        }
        self.defer_route_until(task, now()?.saturating_add(30), "", "profile_probe_failed")?;
        Ok(true)
    }
    /// Puts back a task which a server shutdown interrupted. Unlike an attempt cut off by a crash,
    /// this does not count toward the repeated-interruption limit.
    pub fn requeue_stopped(&mut self, task: Uuid) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if tx
            .execute(
                "UPDATE tasks SET state='queued' WHERE id=?1 AND state='running'",
                [task.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::Conflict);
        }
        bus::recover(&tx)?;
        audit(&tx, "daemon", "task.requeued_on_stop", &task.to_string())?;
        usage::finish(&tx, task, "deferred")?;
        runner_lease_ledger::revoke_active_for_task(&tx, task)?;
        event(&tx, task, "waiting", "service_stopping")?;
        tx.commit().map_err(storage)
    }
    /// Keep a route queued until a known future eligibility time, such as a configured hour-window opening.
    pub fn defer_unavailable_route_until(&mut self, task: Uuid, not_before: i64) -> Result<()> {
        self.defer_route_until(task, not_before, "", "route_unavailable")
    }
    /// Keep a route queued until its known UTC hour window opens and notify task-event consumers once.
    pub fn defer_route_until_window_open(&mut self, task: Uuid, not_before: i64) -> Result<()> {
        self.defer_route_until(task, not_before, "utc_hour_window", "route_unavailable")
    }
    fn defer_route_until(
        &mut self,
        task: Uuid,
        not_before: i64,
        wake_reason: &str,
        why: &str,
    ) -> Result<()> {
        if not_before < 0 {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if tx
            .execute(
                "UPDATE tasks SET state='queued',not_before=?1,wake_reason=?2 WHERE id=?3 AND state='running'",
                params![not_before, wake_reason, task.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::Conflict);
        }
        audit(&tx, "daemon", "task.route_deferred", &task.to_string())?;
        usage::finish(&tx, task, "deferred")?;
        runner_lease_ledger::revoke_active_for_task(&tx, task)?;
        event(&tx, task, "waiting", why)?;
        tx.commit().map_err(storage)
    }
    pub fn fail(&mut self, task: Uuid, error: &Error) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        bus::fail_request(&tx, task)?;
        if tx
            .execute(
                "UPDATE tasks SET state='failed',error_key=?1 WHERE id=?2 AND state='running'",
                params![error.to_string(), task.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::Conflict);
        }
        audit(&tx, "daemon", "task.failed", &task.to_string())?;
        usage::finish(&tx, task, "failed")?;
        runner_lease_ledger::revoke_active_for_task(&tx, task)?;
        event(&tx, task, "failed", &error.to_string())?;
        tx.commit().map_err(storage)
    }
    /// Destination must be selected under DATA_DIR by the trusted caller.
    pub fn backup(&self, destination: &Path) -> Result<()> {
        if destination.exists() {
            return Err(Error::Conflict);
        }
        // A failed or interrupted copy must never be listed or counted as a backup.
        let mut partial = destination.as_os_str().to_owned();
        partial.push(".partial");
        let partial = Path::new(&partial);
        let outcome = self
            .copy_database(partial)
            .and_then(|()| fs::rename(partial, destination).map_err(storage));
        if outcome.is_err() {
            let _ = fs::remove_file(partial);
        }
        outcome
    }
    fn copy_database(&self, destination: &Path) -> Result<()> {
        let mut dest = Connection::open(destination).map_err(storage)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(destination, fs::Permissions::from_mode(0o600)).map_err(storage)?;
        }
        rusqlite::backup::Backup::new(&self.conn, &mut dest)
            .map_err(storage)?
            .run_to_completion(32, Duration::from_millis(1), None)
            .map_err(storage)?;
        let check: String = dest
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(storage)?;
        if check != "ok" {
            return Err(Error::Storage);
        }
        Ok(())
    }
    pub fn verify_audit(&self) -> Result<usize> {
        let mut stmt = self
            .conn
            .prepare("SELECT seq,actor,action,target,previous_hash,hash FROM audit ORDER BY seq")
            .map_err(storage)?;
        let mut rows = stmt.query([]).map_err(storage)?;
        let mut previous = String::new();
        let mut count = 0;
        while let Some(row) = rows.next().map_err(storage)? {
            let seq: i64 = row.get(0).map_err(storage)?;
            let actor: String = row.get(1).map_err(storage)?;
            let action: String = row.get(2).map_err(storage)?;
            let target: String = row.get(3).map_err(storage)?;
            let prev: String = row.get(4).map_err(storage)?;
            let hash: String = row.get(5).map_err(storage)?;
            count += 1;
            if seq != count
                || prev != previous
                || hash != chain_hash(seq, &actor, &action, &target, &prev)?
            {
                return Err(Error::AuditInvalid);
            }
            previous = hash;
        }
        usize::try_from(count).map_err(storage)
    }
}
pub(crate) fn validate_actor(tx: &Transaction<'_>, actor: &Principal) -> Result<()> {
    let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tokens t JOIN users u ON u.id=t.user_id WHERE t.purpose='general' AND t.id=?1 AND u.id=?2 AND u.role=?3 AND t.scope=?4 AND t.revoked=0 AND t.expires_at>?5)",params![actor.token_id.to_string(),actor.user_id.to_string(),actor.role.key(),actor.scope.key(),now()?],|r|r.get(0)).map_err(storage)?;
    if valid {
        Ok(())
    } else {
        Err(Error::Unauthorized)
    }
}
fn issue(tx: &Transaction<'_>, user: Uuid, scope: Scope) -> Result<Secret> {
    Ok(identity::issue_until(tx, user, scope, now()? + 86400 * 30)?.token)
}
fn chain_hash(seq: i64, actor: &str, action: &str, target: &str, prev: &str) -> Result<String> {
    let record = serde_json::to_vec(&(seq, actor, action, target, prev)).map_err(storage)?;
    Ok(digest(&record))
}
fn audit(tx: &Transaction<'_>, actor: &str, action: &str, target: &str) -> Result<()> {
    let last: Option<(i64, String)> = tx
        .query_row(
            "SELECT seq,hash FROM audit ORDER BY seq DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let (seq, prev) = last
        .map(|(seq, hash)| (seq + 1, hash))
        .unwrap_or((1, String::new()));
    let hash = chain_hash(seq, actor, action, target, &prev)?;
    tx.execute(
        "INSERT INTO audit VALUES (?1,?2,?3,?4,?5,?6)",
        params![seq, actor, action, target, prev, hash],
    )
    .map_err(storage)?;
    Ok(())
}
pub(crate) fn event(tx: &Transaction<'_>, task: Uuid, kind: &str, data: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO events(task_id,kind,data) VALUES (?1,?2,?3)",
        params![task.to_string(), kind, data],
    )
    .map_err(storage)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn busy_profile_deferral_survives_restart_and_allows_other_work() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let delayed = db
            .enqueue(&actor, "waiting for login", false, false, "delayed")
            .unwrap();
        assert_eq!(db.claim().unwrap().unwrap().id, delayed.id);
        db.defer_busy_profile(delayed.id).unwrap();
        let next = db
            .enqueue(&actor, "independent", false, false, "next")
            .unwrap();
        assert_eq!(db.claim().unwrap().unwrap().id, next.id);
        db.complete(next.id, "done").unwrap();
        drop(db);
        let mut db = store.open(id).unwrap();
        assert!(db.claim().unwrap().is_none());
        assert_eq!(db.task(&actor, delayed.id).unwrap().state, "queued");
        assert!(
            db.events(&actor, delayed.id, 0)
                .unwrap()
                .iter()
                .any(|event| event.kind == "waiting" && event.data == "profile_busy")
        );
        // Simulate the retry deadline without sleeping or changing the public clock.
        db.conn
            .execute(
                "UPDATE tasks SET not_before=0 WHERE id=?1",
                [delayed.id.to_string()],
            )
            .unwrap();
        assert_eq!(db.claim().unwrap().unwrap().id, delayed.id);
        db.verify_audit().unwrap();
    }
    use super::*;
    pub(crate) fn fixture() -> (tempfile::TempDir, Store, Uuid, Secret) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (id, token) = store
            .bootstrap("Test", "owner", &Secret::new("password for tests".into()))
            .unwrap();
        (dir, store, id, token)
    }
    #[test]
    fn restart_recovery_idempotency_and_audit_tamper() {
        let (_dir, store, id, token) = fixture();
        let mut org = store.open(id).unwrap();
        let p = org.authenticate(&token).unwrap();
        let task = org.enqueue(&p, "Hello", false, false, "key").unwrap();
        assert_eq!(
            org.enqueue(&p, "Hello", false, false, "key").unwrap().id,
            task.id
        );
        assert!(org.enqueue(&p, "Different", false, false, "key").is_err());
        assert_eq!(org.claim().unwrap().unwrap().id, task.id);
        drop(org);
        let mut org = store.open(id).unwrap();
        assert_eq!(org.recover().unwrap(), 1);
        assert_eq!(org.claim().unwrap().unwrap().id, task.id);
        org.complete(task.id, "mock answer").unwrap();
        assert_eq!(org.task(&p, task.id).unwrap().state, "completed");
        assert_eq!(
            org.events(&p, task.id, 0).unwrap().last().unwrap().kind,
            "completed"
        );
        assert!(org.verify_audit().unwrap() >= 5);
        org.conn
            .execute("UPDATE audit SET action='tampered' WHERE seq=2", [])
            .unwrap();
        assert!(matches!(org.verify_audit(), Err(Error::AuditInvalid)));
    }

    #[test]
    fn worker_claim_attempt_is_internal_and_replaced_after_recovery() {
        let (_dir, store, id, token) = fixture();
        let mut org = store.open(id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let task = org
            .enqueue(&actor, "internal attempt", false, false, "attempt-key")
            .unwrap();
        let first = org.claim_for_worker().unwrap().unwrap();
        let (claimed_task, first_attempt) = first.into_parts();
        assert_eq!(claimed_task.id, task.id);
        org.validate_worker_attempt(task.id, first_attempt).unwrap();
        let serialized = serde_json::to_value(&claimed_task).unwrap();
        assert!(serialized.get("attempt_id").is_none());
        drop(org);

        let mut org = store.open(id).unwrap();
        assert_eq!(org.recover().unwrap(), 1);
        let second = org.claim_for_worker().unwrap().unwrap();
        let (reclaimed_task, second_attempt) = second.into_parts();
        assert_eq!(reclaimed_task.id, task.id);
        assert_ne!(first_attempt, second_attempt);
        assert!(matches!(
            org.validate_worker_attempt(task.id, first_attempt),
            Err(Error::Conflict)
        ));
        org.validate_worker_attempt(task.id, second_attempt)
            .unwrap();
    }
    #[test]
    fn a_task_interrupted_twice_is_failed_instead_of_run_again() {
        let (_dir, store, id, token) = fixture();
        let mut org = store.open(id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let task = org
            .enqueue(&actor, "takes the daemon down", false, false, "poison-key")
            .unwrap();
        org.claim_for_worker().unwrap().unwrap();
        assert_eq!(org.recover().unwrap(), 1, "one restart may run it again");
        org.claim_for_worker().unwrap().unwrap();
        assert_eq!(org.recover().unwrap(), 0);
        let failed = org.task(&actor, task.id).unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(failed.error.as_deref(), Some("interrupted_repeatedly"));
        assert!(org.claim_for_worker().unwrap().is_none());
        org.verify_audit().unwrap();
    }
    #[test]
    fn tenant_roles_scopes_and_approvals() {
        let (_dir, store, id, token) = fixture();
        let mut org = store.open(id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let reader = org
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader password 123".into()),
                Role::Reader,
                Scope::Admin,
            )
            .unwrap();
        let guest = org
            .create_user(
                &owner,
                "guest",
                &Secret::new("guest password 123".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let reader = org.authenticate(&reader).unwrap();
        let guest = org.authenticate(&guest).unwrap();
        assert!(org.enqueue(&reader, "no", false, false, "key").is_err());
        let task = org
            .enqueue(&owner, "needs approval", false, true, "approval")
            .unwrap();
        assert!(org.task(&guest, task.id).is_err());
        assert!(org.events(&guest, task.id, 0).is_err());
        assert!(org.claim().unwrap().is_none());
        assert!(org.approve(&reader, task.id).is_err());
        org.approve(&owner, task.id).unwrap();
        assert!(org.claim().unwrap().is_some());
        let public = org
            .enqueue(&owner, "shared", true, false, "public")
            .unwrap();
        assert!(org.task(&guest, public.id).is_ok());
        let (other, _) = store
            .bootstrap("Other", "owner", &Secret::new("another password".into()))
            .unwrap();
        assert!(store.open(other).unwrap().authenticate(&token).is_err());
        assert!(store.open(Uuid::new_v4()).is_err());
        let hash: String = org
            .conn
            .query_row("SELECT hash FROM tokens LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_ne!(hash, token.expose());
        assert_eq!(hash.len(), 64);
    }
    #[test]
    fn online_backup_while_writing_is_consistent() {
        let (dir, store, id, token) = fixture();
        let org = store.open(id).unwrap();
        let writer = store.clone();
        let start = std::sync::Arc::new(std::sync::Barrier::new(2));
        let ready = start.clone();
        let handle = std::thread::spawn(move || {
            let mut db = writer.open(id).unwrap();
            let p = db.authenticate(&token).unwrap();
            ready.wait();
            for i in 0..50 {
                db.enqueue(&p, "input", false, false, &i.to_string())
                    .unwrap();
            }
        });
        start.wait();
        let destination = dir.path().join("backup.sqlite");
        org.backup(&destination).unwrap();
        handle.join().unwrap();
        let backup = OrgStore::open(destination, store.key.clone()).unwrap();
        assert!(backup.verify_audit().is_ok());
        assert_eq!(
            org.conn
                .query_row("SELECT count(*) FROM tasks", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            50
        );
        let mode: String = org
            .conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }
    #[test]
    fn expired_and_revoked_tokens_cannot_authenticate() {
        let (_dir, store, id, token) = fixture();
        let org = store.open(id).unwrap();
        org.conn.execute("UPDATE tokens SET revoked=1", []).unwrap();
        assert!(org.authenticate(&token).is_err());
        org.conn
            .execute("UPDATE tokens SET revoked=0,expires_at=0", [])
            .unwrap();
        assert!(org.authenticate(&token).is_err());
    }
    #[test]
    fn opening_sibling_f3_lineages_fails_before_migration_ddl() {
        fn assert_rejected(version: i64, migrations: &[&str], expected_table: &str) {
            let (_dir, store, id, _token) = fixture();
            let path = store
                .root
                .join("organizations")
                .join(id.to_string())
                .join("store.sqlite");
            {
                let org = store.open(id).unwrap();
                org.conn.execute_batch(
                    "DROP TRIGGER task_chat_question_provenance_immutable_delete; DROP TRIGGER task_chat_question_provenance_immutable_update; DROP INDEX task_chat_question_suspensions_question; DROP TABLE task_chat_question_suspensions; DROP INDEX task_chat_questions_task; DROP TABLE task_chat_questions; DROP TRIGGER collaboration_chat_question_answer_immutable; DROP TRIGGER collaboration_chat_question_definition_immutable; DROP INDEX collaboration_chat_questions_expiry; DROP INDEX collaboration_chat_questions_room_message; DROP TABLE collaboration_chat_questions; DROP INDEX lead_delegation_children_active; DROP TABLE lead_delegation_children; DROP TABLE lead_delegation_permissions; DROP INDEX agent_result_schema_links_schema; DROP TABLE agent_result_schema_links; DROP TABLE agent_result_schema_assignments;",
                ).unwrap();
                for migration in migrations {
                    org.conn.execute_batch(migration).unwrap();
                }
                org.conn
                    .pragma_update(None, "user_version", version)
                    .unwrap();
            }
            assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
            let conn = Connection::open(path).unwrap();
            let current: i64 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(current, version);
            let preserved: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [expected_table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(preserved);
            assert!(!conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='agent_result_schema_assignments')",
                [], |row| row.get::<_, bool>(0),
            ).unwrap());
        }

        assert_rejected(
            36,
            &[include_str!("../migrations/037-chat-questions.sql")],
            "collaboration_chat_questions",
        );
        assert_rejected(
            36,
            &[include_str!("../migrations/038-lead-delegation.sql")],
            "lead_delegation_permissions",
        );
        assert_rejected(
            37,
            &[
                include_str!("../migrations/037-chat-questions.sql"),
                include_str!("../migrations/039-task-chat-question-tools.sql"),
            ],
            "task_chat_questions",
        );

        let (_dir, store, id, _token) = fixture();
        let path = store
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        {
            let org = store.open(id).unwrap();
            org.conn
                .execute_batch("DROP TABLE mailbox_rule_receipt_reservations; DROP INDEX mailbox_rules_source; DROP INDEX mailbox_rules_room; DROP TABLE mailbox_rule_receipts; DROP TABLE mailbox_rules; PRAGMA user_version=40;")
                .unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
        let conn = Connection::open(path).unwrap();
        let current: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(current, 40);
        assert!(!conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='mailbox_rules')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap());
    }

    #[test]
    fn opening_incomplete_schema_47_fails_closed_without_ddl() {
        let (_dir, store, id, _token) = fixture();
        {
            let org = store.open(id).unwrap();
            org.conn
                .execute_batch(
                    "DROP INDEX scheduled_agent_occurrences_hourly; DROP INDEX scheduled_agent_tasks_due; DROP INDEX collaboration_messages_task_created; DROP INDEX execution_attempt_task_state; DROP TABLE scheduled_agent_occurrences; DROP TABLE scheduled_agent_tasks; DROP TABLE task_skill_snapshots; PRAGMA user_version=47;",
                )
                .unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
        let path = store
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        let conn = Connection::open(path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 47);
        let preserved: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='agent_skills')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(preserved);
    }

    #[test]
    fn opening_incomplete_schema_48_fails_closed_without_ddl() {
        let (_dir, store, id, _token) = fixture();
        let path = store
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        {
            let org = store.open(id).unwrap();
            org.conn
                .execute_batch(
                    "DROP INDEX scheduled_agent_occurrences_hourly; DROP INDEX scheduled_agent_tasks_due; DROP INDEX collaboration_messages_task_created; DROP INDEX execution_attempt_task_state; DROP TABLE scheduled_agent_occurrences; DROP TABLE scheduled_agent_tasks; PRAGMA user_version=48;",
                )
                .unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
        let conn = Connection::open(path).unwrap();
        let current: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(current, 48);
        assert!(!conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='scheduled_agent_tasks')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap());
    }

    #[test]
    fn opening_schema_47_with_schedule_migration_markers_fails_before_ddl() {
        let (_dir, store, id, _token) = fixture();
        let path = store
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        {
            let org = store.open(id).unwrap();
            org.conn
                .execute_batch(
                    "DROP INDEX scheduled_agent_occurrences_hourly; DROP INDEX scheduled_agent_tasks_due; DROP TABLE scheduled_agent_occurrences; DROP TABLE scheduled_agent_tasks; PRAGMA user_version=47;",
                )
                .unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
        let conn = Connection::open(path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 47);
        assert!(conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='collaboration_messages_task_created')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap());
        assert!(!conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='scheduled_agent_tasks')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap());
    }

    #[test]
    fn opening_incomplete_schema_49_fails_closed_without_ddl() {
        let (_dir, store, id, _token) = fixture();
        let path = store
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        {
            let org = store.open(id).unwrap();
            org.conn
                .execute_batch(
                    "DROP INDEX inbound_webhook_events_rate; DROP TABLE inbound_webhook_events; PRAGMA user_version=49;",
                )
                .unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
        let conn = Connection::open(path).unwrap();
        let current: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(current, 49);
        assert!(!conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='inbound_webhook_events')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap());
    }

    #[test]
    fn opening_schema_48_with_webhook_markers_fails_before_ddl() {
        let (_dir, store, id, _token) = fixture();
        let path = store
            .root
            .join("organizations")
            .join(id.to_string())
            .join("store.sqlite");
        {
            let org = store.open(id).unwrap();
            org.conn.pragma_update(None, "user_version", 48).unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
        let conn = Connection::open(path).unwrap();
        let current: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(current, 48);
        assert!(conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='inbound_webhooks')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap());
    }

    #[test]
    fn opening_sibling_migration_40_without_rich_block_marker_fails_closed() {
        let (_dir, store, id, _token) = fixture();
        {
            let org = store.open(id).unwrap();
            org.conn
                .execute_batch("ALTER TABLE collaboration_messages DROP COLUMN rich_blocks_json")
                .unwrap();
            org.conn.pragma_update(None, "user_version", 40).unwrap();
        }
        assert!(matches!(store.open(id), Err(Error::MigrationCompatibility)));
    }

    #[test]
    fn execution_is_part_of_idempotency_and_failures_are_durable() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let execution = Execution::Mechanical {
            operation: botbook_core::MechanicalOperation::Sha256,
        };
        let request = EnqueueRequest {
            input: "abc",
            shared: false,
            approval: false,
            key: "mechanical",
            execution: &execution,
            agent_id: None,
            session_id: None,
            channel_id: None,
        };
        let task = db.enqueue_request(&actor, &request).unwrap();
        assert_eq!(task.execution, execution);
        assert!(matches!(
            db.enqueue(&actor, "abc", false, false, "mechanical"),
            Err(Error::Conflict)
        ));
        let claim = db.claim().unwrap().unwrap();
        assert_eq!(claim.execution, execution);
        db.fail(task.id, &Error::DriverUnavailable).unwrap();
        drop(db);
        let db = store.open(id).unwrap();
        let failed = db.task(&actor, task.id).unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(failed.error.as_deref(), Some("driver_unavailable"));
        assert_eq!(
            db.events(&actor, task.id, 0).unwrap().last().unwrap().kind,
            "failed"
        );
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions() {
        fn base() -> Connection {
            Connection::open_in_memory().unwrap()
        }
        fn result_schema(conn: &Connection) {
            conn.execute_batch("CREATE TABLE agent_result_schema_assignments(agent_id,revision,updated_by,updated_at); CREATE TABLE agent_result_schema_links(agent_id,schema_id); CREATE INDEX agent_result_schema_links_schema ON agent_result_schema_links(schema_id,agent_id);").unwrap();
        }
        fn chat_schema(conn: &Connection) {
            conn.execute_batch("CREATE TABLE collaboration_chat_questions(id,room_id,message_id,created_by,idempotency_key,request_hash,prompt,kind,choices_json,created_at,expires_at,answered_at,answer_json,answered_by,answer_idempotency_key,answer_hash); CREATE INDEX collaboration_chat_questions_room_message ON collaboration_chat_questions(room_id,message_id); CREATE INDEX collaboration_chat_questions_expiry ON collaboration_chat_questions(expires_at); CREATE TRIGGER collaboration_chat_question_definition_immutable BEFORE UPDATE ON collaboration_chat_questions BEGIN SELECT 1; END; CREATE TRIGGER collaboration_chat_question_answer_immutable BEFORE UPDATE ON collaboration_chat_questions BEGIN SELECT 1; END;").unwrap();
        }
        fn delegation_schema(conn: &Connection) {
            conn.execute_batch("CREATE TABLE lead_delegation_permissions(lead_agent_id,allow_create,allow_remove,allow_call,max_children,revision,updated_by,authorization_token_id); CREATE TABLE lead_delegation_children(lead_agent_id,child_agent_id,created_by_task_id,active,created_at,removed_at); CREATE INDEX lead_delegation_children_active ON lead_delegation_children(lead_agent_id,active);").unwrap();
        }
        fn question_tools_schema(conn: &Connection) {
            conn.execute_batch("CREATE TABLE task_chat_questions(question_id,task_id,room_id,agent_id,authorization_token_id,call_sequence,created_at); CREATE TABLE task_chat_question_suspensions(task_id,question_id,created_at);").unwrap();
        }
        fn mailbox_schema(conn: &Connection) {
            conn.execute_batch("CREATE TABLE mailbox_rules(id,host,port,transport,mailbox,username,credential_ciphertext,room_id,agent_id,authorization_token_id,created_by,enabled,uidvalidity,last_uid,revision,created_at,updated_at); CREATE INDEX mailbox_rules_room ON mailbox_rules(room_id,created_at,id); CREATE UNIQUE INDEX mailbox_rules_source ON mailbox_rules(host,port,mailbox,username); CREATE TABLE mailbox_rule_uidvalidity_history(rule_id,uidvalidity,created_by,reason,created_at); CREATE INDEX mailbox_rule_uidvalidity_history_rule ON mailbox_rule_uidvalidity_history(rule_id,created_at); CREATE TABLE mailbox_rule_receipts(rule_id,uidvalidity,uid,body_sha256,message_size_bytes,reason,outcome,message_id,task_id,received_at);").unwrap();
        }
        fn mailbox_reservation_schema(conn: &Connection) {
            conn.execute_batch("CREATE TABLE mailbox_rule_receipt_reservations(rule_id,uidvalidity,uid,body_sha256,message_size_bytes,expected_revision,expected_uidvalidity,expected_cursor_uid,reserved_at);").unwrap();
        }
        fn mailbox_task_revision_schema(conn: &Connection) {
            conn.execute_batch("ALTER TABLE mailbox_rule_receipts ADD COLUMN rule_revision;")
                .unwrap();
        }

        let v35 = base();
        assert!(validate_migration_lineage(&v35, 35).is_ok());

        let result36 = base();
        result_schema(&result36);
        assert!(validate_migration_lineage(&result36, 36).is_ok());

        let chat36 = base();
        chat_schema(&chat36);
        assert!(matches!(
            validate_migration_lineage(&chat36, 36),
            Err(Error::MigrationCompatibility)
        ));

        let delegation36 = base();
        delegation_schema(&delegation36);
        assert!(matches!(
            validate_migration_lineage(&delegation36, 36),
            Err(Error::MigrationCompatibility)
        ));

        let tools37 = base();
        chat_schema(&tools37);
        question_tools_schema(&tools37);
        assert!(matches!(
            validate_migration_lineage(&tools37, 37),
            Err(Error::MigrationCompatibility)
        ));

        let result37 = base();
        result_schema(&result37);
        chat_schema(&result37);
        assert!(validate_migration_lineage(&result37, 37).is_ok());

        let result38 = base();
        result_schema(&result38);
        chat_schema(&result38);
        delegation_schema(&result38);
        assert!(validate_migration_lineage(&result38, 38).is_ok());

        let schedule40 = base();
        result_schema(&schedule40);
        chat_schema(&schedule40);
        delegation_schema(&schedule40);
        question_tools_schema(&schedule40);
        assert!(matches!(
            validate_migration_lineage(&schedule40, 40),
            Err(Error::MigrationCompatibility)
        ));
        mailbox_schema(&schedule40);
        assert!(validate_migration_lineage(&schedule40, 40).is_ok());

        let incomplete41 = base();
        result_schema(&incomplete41);
        chat_schema(&incomplete41);
        delegation_schema(&incomplete41);
        question_tools_schema(&incomplete41);
        mailbox_schema(&incomplete41);
        assert!(matches!(
            validate_migration_lineage(&incomplete41, 41),
            Err(Error::MigrationCompatibility)
        ));
        mailbox_reservation_schema(&incomplete41);
        assert!(validate_migration_lineage(&incomplete41, 41).is_ok());

        let incomplete42 = base();
        result_schema(&incomplete42);
        chat_schema(&incomplete42);
        delegation_schema(&incomplete42);
        question_tools_schema(&incomplete42);
        mailbox_schema(&incomplete42);
        mailbox_reservation_schema(&incomplete42);
        assert!(matches!(
            validate_migration_lineage(&incomplete42, 42),
            Err(Error::MigrationCompatibility)
        ));
        mailbox_task_revision_schema(&incomplete42);
        assert!(validate_migration_lineage(&incomplete42, 42).is_ok());

        let wrong = base();
        wrong.execute_batch("CREATE TABLE agent_result_schema_assignments(agent_id,revision,updated_by); CREATE TABLE agent_result_schema_links(agent_id,schema_id); CREATE INDEX agent_result_schema_links_schema ON agent_result_schema_links(schema_id,agent_id);").unwrap();
        assert!(matches!(
            validate_migration_lineage(&wrong, 36),
            Err(Error::MigrationCompatibility)
        ));

        let incomplete38 = base();
        result_schema(&incomplete38);
        chat_schema(&incomplete38);
        assert!(matches!(
            validate_migration_lineage(&incomplete38, 38),
            Err(Error::MigrationCompatibility)
        ));
    }

    #[test]
    fn schema41_requires_remote_desktop_session_leases() {
        let (_dir, store, org_id, _token) = fixture();
        let db = store.open(org_id).unwrap();
        db.conn
            .execute_batch(
                "DROP TABLE remote_artifact_receipts;
                 DROP TABLE remote_artifact_grants;
                 DROP TABLE approved_node_certificates;",
            )
            .unwrap();
        assert!(validate_migration_lineage(&db.conn, 52).is_ok());

        let collision = Connection::open_in_memory().unwrap();
        collision
            .execute_batch(
                "CREATE TABLE remote_artifact_grants(transfer_id TEXT PRIMARY KEY); PRAGMA user_version=52;",
            )
            .unwrap();
        assert!(matches!(
            validate_migration_lineage(&collision, 52),
            Err(Error::MigrationCompatibility)
        ));
    }

    #[test]
    fn schema42_requires_approved_node_certificate_fingerprint() {
        let (_dir, store, org_id, _token) = fixture();
        let db = store.open(org_id).unwrap();
        db.conn
            .execute_batch(
                "DROP TABLE remote_artifact_receipts;
                 DROP TABLE remote_artifact_grants;",
            )
            .unwrap();
        assert!(validate_migration_lineage(&db.conn, 53).is_ok());

        let collision = Connection::open_in_memory().unwrap();
        collision
            .execute_batch(
                "CREATE TABLE scheduled_tasks(id TEXT PRIMARY KEY); PRAGMA user_version=53;",
            )
            .unwrap();
        assert!(matches!(
            validate_migration_lineage(&collision, 53),
            Err(Error::MigrationCompatibility)
        ));
    }

    #[test]
    fn schema43_requires_remote_artifact_grant_and_receipt_fingerprints() {
        let (_dir, store, org_id, _token) = fixture();
        let db = store.open(org_id).unwrap();
        assert!(validate_migration_lineage(&db.conn, 54).is_ok());

        let collision = Connection::open_in_memory().unwrap();
        collision
            .execute_batch(
                "CREATE TABLE remote_artifact_grants(transfer_id); PRAGMA user_version=54;",
            )
            .unwrap();
        assert!(matches!(
            validate_migration_lineage(&collision, 54),
            Err(Error::MigrationCompatibility)
        ));
    }
}
