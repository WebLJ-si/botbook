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
