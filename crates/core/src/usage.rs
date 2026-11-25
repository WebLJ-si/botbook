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

/// Explicit operator-entered rates for one profile, expressed as decimal EUR per million tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TokenPriceRates {
    pub input_eur_per_million: String,
    pub cached_input_eur_per_million: String,
    pub output_eur_per_million: String,
}

/// Revisioned profile price estimate; a missing rate schedule remains explicitly unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ProfileTokenPricing {
    pub profile_id: Uuid,
    pub revision: i64,
    pub rates: Option<TokenPriceRates>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TokenPriceSnapshot {
    pub revision: i64,
    pub rates: TokenPriceRates,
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
    /// Revision and rates captured when this execution attempt started.
    pub pricing: Option<TokenPriceSnapshot>,
    /// Not inferred from token counts, failures or the absence of a rate-limit event.
    pub quota_percent: Option<u8>,
    /// Estimate computed only from provider-reported tokens and the attempt's explicit rate snapshot.
    pub cost_eur: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UsagePage {
    pub attempts: Vec<UsageAttempt>,
    pub next_before: Option<i64>,
}
