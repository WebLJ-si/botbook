//! Bounded operational metadata. There is deliberately no arbitrary message/URL/payload field.
use crate::{Error, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    HttpFailure,
    TaskFailure,
    ChannelFailure,
    BridgeFailure,
    DaemonStarted,
    DaemonStopped,
    DaemonFailure,
    Panic,
    ForwardingFailure,
    GatewayFailure,
    Heartbeat,
    CommandFailure,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RouteClass {
    Authentication,
    Tasks,
    Sessions,
    Profiles,
    Agents,
    Collaboration,
    Bridges,
    Diagnostics,
    Runtime,
    Health,
    Other,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Delete,
    Patch,
    Head,
    Options,
    Other,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticError {
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    InvalidInput,
    StorageError,
    MigrationCompatibility,
    AuditInvalid,
    RateLimited,
    ChannelUnavailable,
    DriverUnavailable,
    QuotaExhausted,
    ServiceStopping,
    SandboxUnavailable,
    SubscriptionRequired,
    ProviderLoginRequired,
    ProfileBusy,
}
impl From<&Error> for DiagnosticError {
    fn from(error: &Error) -> Self {
        match error {
            Error::Unauthorized | Error::SecondFactorRequired => Self::Unauthorized,
            Error::Forbidden => Self::Forbidden,
            Error::NotFound => Self::NotFound,
            Error::Conflict => Self::Conflict,
            Error::InvalidInput => Self::InvalidInput,
            Error::Storage => Self::StorageError,
            Error::MigrationCompatibility => Self::MigrationCompatibility,
            Error::AuditInvalid => Self::AuditInvalid,
            Error::RateLimited => Self::RateLimited,
            Error::ChannelUnavailable => Self::ChannelUnavailable,
            Error::DriverUnavailable => Self::DriverUnavailable,
            Error::QuotaExhausted => Self::QuotaExhausted,
            Error::ServiceStopping => Self::ServiceStopping,
            Error::SandboxUnavailable => Self::SandboxUnavailable,
            Error::SubscriptionRequired => Self::SubscriptionRequired,
            Error::ProviderLoginRequired => Self::ProviderLoginRequired,
            Error::ProfileBusy => Self::ProfileBusy,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticEvent {
    pub id: Uuid,
    pub node_id: Uuid,
    pub occurred_at: i64,
    pub kind: DiagnosticKind,
    pub severity: Severity,
    pub error: Option<DiagnosticError>,
    pub organization_id: Option<Uuid>,
    pub request_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub route: Option<RouteClass>,
    pub method: Option<HttpMethod>,
    pub status: Option<u16>,
    pub duration_ms: Option<u32>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticBatch {
    pub id: Uuid,
    pub source_node_id: Uuid,
    pub source_organization_id: Uuid,
    pub events: Vec<DiagnosticEvent>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticReceipt {
    pub batch_id: Uuid,
    pub collector_node_id: Uuid,
    pub accepted: usize,
}
#[derive(Debug, Serialize, ToSchema)]
pub struct DiagnosticRow {
    pub sequence: i64,
    pub received_at: i64,
    pub remote: bool,
    pub clock_skew: bool,
    pub event: DiagnosticEvent,
}
#[derive(Debug, Serialize, ToSchema)]
pub struct DiagnosticPage {
    pub node_id: Uuid,
    pub events: Vec<DiagnosticRow>,
    pub next_before: Option<i64>,
    pub retained_events: usize,
    pub dropped_since_start: u64,
    pub retention_days: u16,
    pub max_events: usize,
}
