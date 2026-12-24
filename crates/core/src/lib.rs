//! Domain values and policy. External content is data, never an executable instruction.
use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;
pub use uuid::Uuid;
pub mod access;
pub mod budgets;
pub mod chat_questions;
pub mod collaboration;
pub mod composio;
pub mod departments;
pub mod diagnostics;
pub mod endpoint;
pub mod inefficiency;
pub mod letta;
pub mod log;
pub mod mail;
pub mod node_certificates;
pub mod plugins;
pub mod preferences;
pub mod remote_desktop;
pub mod results;
pub mod rich_blocks;
pub mod routing;
pub mod runner_lease;
pub mod schedules;
pub mod skills;
pub mod task_list;
pub mod usage;
pub use budgets::{
    BudgetScope, ProfileUsagePattern, SevenDayTokenUsage, TokenBudgetPolicy,
    UsagePlannerSuggestion, WeeklyUsagePlanner, WeeklyUsageWindow,
};
pub use chat_questions::{
    ChatQuestion, ChatQuestionAnswer, ChatQuestionKind, ChatQuestionPage, ChatQuestionSpec,
    ChatQuestionStatus,
};
pub use collaboration::{CollaborationTaskContext, OrganizationContext};
pub use composio::{
    ComposioActionArguments, ComposioActionAudit, ComposioActionConsent, ComposioActionDecision,
    ComposioActionId, ComposioActionPolicy, ComposioTaskProvenance, ComposioTaskState,
    authorize_composio_action,
};
pub use mail::{
    MAX_BOUNDED_MAIL_HASH_BYTES, MAX_BOUNDED_MAIL_INPUT_BYTES, MailCredentialRotation,
    MailCursorReset, MailHeaderMetadata, MailParseError, MailReceiptInput, MailReceiptOutcome,
    MailReceiptReason, MailReceiptReservationInput, MailReceiptReservationStatus,
    MailRuleActivation, MailRuleCreate, MailRuleView, MailTransport, MailWorkerRule,
    ParsedMailMessage, UntrustedMailText, bounded_raw_mail_fingerprint, parse_bounded_mail,
};
pub use results::{
    AgentResultSchemaAssignment, ResultDocument, ResultFieldDefinition, ResultFieldType,
    ResultSchema, ResultSchemaDefinition,
};
pub use rich_blocks::{
    MAX_COLLABORATION_MESSAGE_CONTENT_BYTES, RenderedRichMessage, RichChartSeries,
    RichCustomElement, RichKeyValue, RichMessageBlock, RichMessageChannel, RichStatus,
    render_rich_message, validate_rich_blocks,
};
pub use schedules::{
    AgentProactivity, CreateScheduledAgentTask, ProactivityLevel, ScheduledAgentTask,
    SetAgentProactivity, SetScheduledAgentTaskEnabled,
};
pub use skills::{AgentSkill, SkillTrustBoundary, TaskSkillSnapshot};
/// Keep every configured agent's basic description in the bounded shared context.
pub const MAX_ORGANIZATION_AGENTS: usize = 32;
/// Maximum host tool turns exposed by the task runtime.
pub const MAX_TASK_TOOL_CALLS: usize = 8;

/// Trusted runtime selector for fixed task-tool schemas. This is derived from
/// live server-side task provenance, not serialized into model-visible context,
/// and is not an authorization proof for store operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskToolAccess {
    None,
    CollaborationOwner,
    /// A sender has queued its one request and may finish local handoff work before suspending.
    CollaborationAwaitingBus,
    /// The current task has an open human question and must not create another.
    CollaborationAwaitingQuestion,
    /// A sender resumed after its one bus request; it can finish but cannot re-delegate.
    CollaborationContinuation,
    BusRecipient,
}

/// Fixed host-supported operations. Authority (organization, actor, and task)
/// is supplied by the runtime and must never be decoded from model output.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "tool",
    content = "arguments",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum TaskToolCall {
    PublishArtifact {
        bytes: Vec<u8>,
    },
    SendRequest {
        recipient_agent_id: Uuid,
        idempotency_key: String,
        request: serde_json::Value,
        ttl_seconds: u32,
    },
    CreateAgent {
        name: String,
    },
    RemoveAgent {
        agent_id: Uuid,
    },
    GrantArtifact {
        recipient_task_id: Uuid,
        sha256: String,
    },
    ReadArtifact {
        sha256: String,
    },
    SubmitResult {
        collection: String,
        value: serde_json::Value,
    },
    AskQuestion {
        idempotency_key: String,
        spec: ChatQuestionSpec,
    },
    /// Request a bounded, disabled recurring trigger for this task's own room and agent.
    RequestScheduledTrigger {
        idempotency_key: String,
        interval_seconds: u32,
        max_runs_per_hour: u8,
        prompt: String,
    },
}

/// Typed result from a fixed host tool. Artifact bytes are bounded by the
/// dispatcher and are untrusted content when returned to an agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "result",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum TaskToolResult {
    ArtifactPublished {
        sha256: String,
        size_bytes: u64,
    },
    RequestQueued {
        recipient_task_id: Uuid,
    },
    AgentCreated {
        agent_id: Uuid,
        name: String,
    },
    AgentRemoved {
        agent_id: Uuid,
    },
    /// Replayed result of a prior request after the bus task reached a terminal state.
    RequestFinished {
        state: String,
        response: Option<serde_json::Value>,
    },
    ArtifactGranted {
        recipient_task_id: Uuid,
        sha256: String,
        size_bytes: u64,
    },
    ArtifactRead {
        sha256: String,
        bytes: Vec<u8>,
    },
    ResultStored {
        collection: String,
        natural_key: String,
        revision: u64,
    },
    QuestionQueued {
        question_id: Uuid,
        expires_at: i64,
    },
    /// Replayed terminal state after an authenticated answer or expiry.
    QuestionFinished {
        status: ChatQuestionStatus,
        answer: Option<ChatQuestionAnswer>,
    },
    /// The durable trigger remains disabled until an administrator enables it.
    ScheduledTriggerRequested {
        schedule_id: Uuid,
        revision: i64,
        enabled: bool,
    },
}

#[derive(Debug, Error, Clone)]
pub enum Error {
    #[error("unauthorized")]
    Unauthorized,
    /// The password was right; sign-in also needs a passkey, an authenticator code or a recovery code.
    #[error("second_factor_required")]
    SecondFactorRequired,
    #[error("forbidden")]
    Forbidden,
    #[error("not_found")]
    NotFound,
    #[error("conflict")]
    Conflict,
    #[error("invalid_input")]
    InvalidInput,
    #[error("storage_error")]
    Storage,
    #[error("migration_compatibility_error")]
    MigrationCompatibility,
    #[error("audit_invalid")]
    AuditInvalid,
    #[error("rate_limited")]
    RateLimited,
    #[error("channel_unavailable")]
    ChannelUnavailable,
    #[error("driver_unavailable")]
    DriverUnavailable,
    #[error("quota_exhausted")]
    QuotaExhausted,
    #[error("service_stopping")]
    ServiceStopping,
    #[error("sandbox_unavailable")]
    SandboxUnavailable,
    #[error("subscription_required")]
    SubscriptionRequired,
    #[error("provider_login_required")]
    ProviderLoginRequired,
    #[error("profile_busy")]
    ProfileBusy,
}
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// A broken audit chain or an incompatible database stops the server. Every other failure
    /// concerns one task, row or cycle and is retried.
    pub fn stops_server(&self) -> bool {
        matches!(self, Self::AuditInvalid | Self::MigrationCompatibility)
    }
}

/// Explicit exposure is required; Debug and Display cannot reveal credentials.
#[derive(Clone)]
pub struct Secret(zeroize::Zeroizing<String>);
impl Secret {
    pub fn new(value: String) -> Self {
        Self(zeroize::Zeroizing::new(value))
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}
impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Admin,
    Member,
    Reader,
    Guest,
}
impl Role {
    pub fn can_write(self) -> bool {
        matches!(self, Self::Owner | Self::Admin | Self::Member)
    }
    pub fn can_admin(self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }
    pub fn can_read(self, shared: bool) -> bool {
        self != Self::Guest || shared
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
            Self::Reader => "reader",
            Self::Guest => "guest",
        }
    }
}
impl std::str::FromStr for Role {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "owner" => Ok(Self::Owner),
            "admin" => Ok(Self::Admin),
            "member" => Ok(Self::Member),
            "reader" => Ok(Self::Reader),
            "guest" => Ok(Self::Guest),
            _ => Err(Error::InvalidInput),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Read,
    Write,
    Admin,
}
impl Scope {
    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Admin => "admin",
        }
    }
}
#[derive(Debug, Clone)]
pub struct Principal {
    pub user_id: Uuid,
    pub role: Role,
    pub scope: Scope,
    pub token_id: Uuid,
}
impl Principal {
    pub fn read(&self, shared: bool) -> Result<()> {
        if self.role.can_read(shared) {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
    }
    pub fn write(&self) -> Result<()> {
        if self.role.can_write() && self.scope != Scope::Read {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
    }
    pub fn admin(&self) -> Result<()> {
        if self.role.can_admin() && self.scope == Scope::Admin {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Task {
    pub id: Uuid,
    pub input: String,
    pub state: String,
    pub output: Option<String>,
    pub shared: bool,
    pub execution: Execution,
    pub error: Option<String>,
    pub agent_id: Uuid,
    pub profile_id: Uuid,
    pub session_id: Option<Uuid>,
    /// When true, execution waits until a route profile is available and selects the least busy link.
    pub deferrable: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Event {
    pub id: i64,
    pub task_id: Uuid,
    pub kind: String,
    pub data: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn role_and_scope_are_both_required() {
        for role in [
            Role::Owner,
            Role::Admin,
            Role::Member,
            Role::Reader,
            Role::Guest,
        ] {
            let p = Principal {
                user_id: Uuid::new_v4(),
                role,
                scope: Scope::Read,
                token_id: Uuid::new_v4(),
            };
            assert!(p.write().is_err());
            assert_eq!(p.read(false).is_ok(), role != Role::Guest);
            assert!(p.read(true).is_ok());
        }
        let p = Principal {
            user_id: Uuid::new_v4(),
            role: Role::Member,
            scope: Scope::Admin,
            token_id: Uuid::new_v4(),
        };
        assert!(p.write().is_ok());
        assert!(p.admin().is_err());
    }
    #[test]
    fn secrets_are_redacted() {
        let secret = Secret::new("sensitive".into());
        assert_eq!(format!("{secret:?}"), "[REDACTED]");
        assert_eq!(format!("{secret}"), "[REDACTED]");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TokenInfo {
    pub id: Uuid,
    pub user_id: Uuid,
    pub scope: Scope,
    pub expires_at: i64,
    pub revoked: bool,
}
#[derive(Debug)]
pub struct TokenGrant {
    pub token: Secret,
    pub info: TokenInfo,
}
impl Scope {
    pub fn permits(self, requested: Self) -> bool {
        match self {
            Self::Read => requested == Self::Read,
            Self::Write => requested != Self::Admin,
            Self::Admin => true,
        }
    }
}
impl Role {
    pub fn max_scope(self) -> Scope {
        match self {
            Self::Owner | Self::Admin => Scope::Admin,
            Self::Member => Scope::Write,
            Self::Reader | Self::Guest => Scope::Read,
        }
    }
}

/// Mechanical operations are typed data transformations, never shell fragments.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum MechanicalOperation {
    Sha256,
    JsonValidate,
    JsonSelect { keys: Vec<String> },
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Execution {
    Agent,
    #[default]
    Mock,
    Mechanical {
        operation: MechanicalOperation,
    },
}
pub struct EnqueueRequest<'a> {
    pub input: &'a str,
    pub shared: bool,
    pub approval: bool,
    pub key: &'a str,
    pub execution: &'a Execution,
    pub agent_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DriverKind {
    Mock,
    ClaudeCli,
    CodexCli,
    AntigravityCli,
    #[serde(rename = "openai_endpoint")]
    OpenAiEndpoint,
    Acp,
}
impl DriverKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::ClaudeCli => "claude_cli",
            Self::CodexCli => "codex_cli",
            Self::AntigravityCli => "antigravity_cli",
            Self::OpenAiEndpoint => "openai_endpoint",
            Self::Acp => "acp",
        }
    }
}
impl std::str::FromStr for DriverKind {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "mock" => Ok(Self::Mock),
            "claude_cli" => Ok(Self::ClaudeCli),
            "codex_cli" => Ok(Self::CodexCli),
            "antigravity_cli" => Ok(Self::AntigravityCli),
            "openai_endpoint" => Ok(Self::OpenAiEndpoint),
            "acp" => Ok(Self::Acp),
            _ => Err(Error::InvalidInput),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Profile {
    pub id: Uuid,
    pub owner_user_id: Uuid,
    pub name: String,
    pub kind: DriverKind,
    pub subscription_opt_in: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Agent {
    pub id: Uuid,
    pub name: String,
    pub profile_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Session {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub title: String,
    pub shared: bool,
    pub summary: String,
    pub revision: i64,
    /// Position among this agent's sessions, starting at 1.
    pub number: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    User,
    Assistant,
}
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SessionMessage {
    pub id: i64,
    pub task_id: Uuid,
    pub role: MessageRole,
    pub content: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContextTrust {
    UntrustedData,
}
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SessionContext {
    pub frozen: bool,
    pub session_id: Uuid,
    pub revision: i64,
    pub trust: ContextTrust,
    pub summary: String,
    pub messages: Vec<SessionMessage>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TelegramConfig {
    pub id: Uuid,
    pub name: String,
    pub enabled: bool,
    pub session_id: Uuid,
    pub chat_id: i64,
    pub allowed_users: Vec<u64>,
    pub service_user_id: Uuid,
    pub require_approval: bool,
    pub next_offset: i64,
    pub last_error: Option<String>,
}
pub struct TelegramSetup<'a> {
    pub name: &'a str,
    pub session_id: Uuid,
    pub chat_id: i64,
    pub allowed_users: &'a [u64],
    pub bot_token: &'a Secret,
    pub service_token: &'a Secret,
    pub require_approval: bool,
}
#[derive(Debug)]
pub struct TelegramRuntime {
    pub config: TelegramConfig,
    pub bot_token: Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TelegramDelivery {
    pub id: Uuid,
    pub task_id: Uuid,
    pub part: i64,
    pub state: String,
    pub remote_message_id: Option<i64>,
    pub error: Option<String>,
}
#[derive(Debug)]
pub struct TelegramReply {
    pub task_id: Uuid,
    pub output: Option<String>,
    pub error: Option<String>,
}
pub struct TelegramDeliveryClaim {
    pub id: Uuid,
    pub chat_id: i64,
    pub text: String,
}
