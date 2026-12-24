//! Narrow UTC interval schedules for one authorized agent in one room.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A durable schedule is disabled on creation and starts its first interval when enabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ScheduledAgentTask {
    pub id: Uuid,
    pub room_id: Uuid,
    pub agent_id: Uuid,
    pub profile_id: Uuid,
    pub prompt: String,
    pub interval_seconds: u32,
    pub max_runs_per_hour: u8,
    pub allow_unknown_budget: bool,
    pub enabled: bool,
    /// Unix UTC seconds for the next due occurrence.
    pub next_run_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateScheduledAgentTask {
    pub room_id: Uuid,
    pub agent_id: Uuid,
    pub profile_id: Uuid,
    pub prompt: String,
    /// Fixed interval in UTC seconds, bounded by the API/store to 60 seconds–30 days.
    pub interval_seconds: u32,
    /// Rolling UTC-hour ceiling, bounded to 1–8 runs for this schedule.
    pub max_runs_per_hour: u8,
    /// Paid providers with no reliable remaining-quota signal require explicit administrator consent.
    pub allow_unknown_budget: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetScheduledAgentTaskEnabled {
    pub enabled: bool,
    pub expected_revision: i64,
    /// Explicit administrator consent for an enabled paid-provider schedule whose quota is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_unknown_budget: Option<bool>,
}

/// Preset chosen by an administrator. `off` keeps the stored text and level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProactivityLevel {
    Off,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct AgentProactivity {
    pub agent_id: Uuid,
    pub level: ProactivityLevel,
    pub enabled: bool,
    pub instructions: String,
    pub interval_seconds: u32,
    pub next_run_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetAgentProactivity {
    pub level: ProactivityLevel,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub interval_seconds: u32,
    /// Consent to spend the profile's quota without anybody asking.
    #[serde(default)]
    pub consent: bool,
}
