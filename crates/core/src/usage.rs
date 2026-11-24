//! Execution observations are not subscription quota or billing estimates.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TokenUsage {
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UsageAttempt {
    pub sequence: i64,
    pub id: Uuid,
    pub task_id: Uuid,
    pub agent_id: Uuid,
    pub profile_id: Uuid,
    pub driver_kind: String,
    pub state: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub measurement: String,
    pub tokens: Option<TokenUsage>,
    /// Not inferred from token counts, failures or the absence of a rate-limit event.
    pub quota_percent: Option<u8>,
    /// No price schedule or currency conversion is assumed.
    pub cost_eur: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UsagePage {
    pub attempts: Vec<UsageAttempt>,
    pub next_before: Option<i64>,
}
