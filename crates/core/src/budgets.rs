//! Observe-only token budgets. Token observations are provider-reported and never imply price or quota.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", content = "agent_id", rename_all = "snake_case")]
pub enum BudgetScope {
    Organization,
    Agent(Uuid),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetMode {
    #[default]
    ObserveOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TokenBudgetPolicy {
    pub scope: BudgetScope,
    /// None means no configured threshold. Configured policies remain observe-only.
    pub limit_tokens: Option<u64>,
    pub mode: BudgetMode,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SevenDayTokenUsage {
    /// Sum of provider-reported input plus output tokens. Cached input is a subset of input.
    pub observed_tokens: u64,
}

/// A bounded seven-day usage window. The token total stays null if no provider
/// measurement was reported; unmeasured_attempts identifies incomplete observations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct WeeklyUsageWindow {
    pub start_at: i64,
    pub end_at: i64,
    pub observed_tokens: Option<u64>,
    pub measured_attempts: u64,
    pub unmeasured_attempts: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ProfileUsagePattern {
    pub profile_id: Uuid,
    pub profile_name: String,
    pub driver_kind: String,
    pub windows: Vec<WeeklyUsageWindow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UsagePlannerSuggestion {
    ConfiguredTokenBudgetHeadroom,
}

/// Read-only usage summary. Projection is the mean of up to three prior complete
/// seven-day windows. Suggestions compare it only with explicit configured token headroom.
/// Neither value estimates subscription quota or price.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct WeeklyUsagePlanner {
    pub generated_at: i64,
    pub organization_limit_tokens: Option<u64>,
    pub organization_window: WeeklyUsageWindow,
    pub configured_threshold_remaining_tokens: Option<u64>,
    pub threshold_exceeded: Option<bool>,
    pub suggestion: Option<UsagePlannerSuggestion>,
    pub provider_quota_remaining: Option<u64>,
    pub quota_percent: Option<u8>,
    pub cost_eur: Option<String>,
    pub projected_need_tokens: Option<u64>,
    pub profiles: Vec<ProfileUsagePattern>,
    pub profiles_truncated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_types_are_observe_only_and_scope_is_explicit() {
        assert_eq!(BudgetMode::default(), BudgetMode::ObserveOnly);
        let scope = BudgetScope::Agent(Uuid::from_u128(7));
        let encoded = serde_json::to_string(&scope).unwrap();
        assert_eq!(
            serde_json::from_str::<BudgetScope>(&encoded).unwrap(),
            scope
        );
        assert!(serde_json::from_str::<BudgetMode>("\"enforce\"").is_err());
    }
}
