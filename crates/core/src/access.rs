//! Who may use which agent and account, and how much. No rule means no restriction.
use crate::{Role, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One agent on one AI account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountRule {
    pub profile_id: Uuid,
    pub allowed: bool,
    /// Provider-reported input plus output tokens in a rolling seven days.
    pub weekly_tokens: Option<u64>,
    /// The agent leaves the account alone once the provider reports this percent used.
    pub max_account_percent: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountBlock {
    NotAllowed,
    TokenLimit,
    AccountPercent,
    /// A percent limit exists but no recent reading, so the limit cannot be honoured.
    PercentUnknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct AccountRuleStatus {
    pub agent_id: Uuid,
    pub profile_id: Uuid,
    pub allowed: bool,
    pub weekly_tokens: Option<u64>,
    pub max_account_percent: Option<u8>,
    pub used_tokens: u64,
    pub account_percent: Option<u8>,
    pub percent_observed_at: Option<i64>,
    pub blocked: Option<AccountBlock>,
}

/// Restrictions of one person. Owners and administrators are never restricted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UserRule {
    pub all_agents: bool,
    /// Only read while `all_agents` is false.
    pub agent_ids: Vec<Uuid>,
    pub weekly_tokens: Option<u64>,
    /// Absent means every AI account.
    #[serde(default = "every_account")]
    pub all_profiles: bool,
    /// Only read while `all_profiles` is false.
    #[serde(default)]
    pub profile_ids: Vec<Uuid>,
    /// The person waits once the provider reports this percent of an account used.
    #[serde(default)]
    pub max_account_percent: Option<u8>,
}

fn every_account() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct UserRuleStatus {
    pub user_id: Uuid,
    pub username: String,
    pub role: Role,
    pub all_agents: bool,
    pub agent_ids: Vec<Uuid>,
    pub weekly_tokens: Option<u64>,
    pub all_profiles: bool,
    pub profile_ids: Vec<Uuid>,
    pub max_account_percent: Option<u8>,
    pub used_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct AccessOverview {
    /// Only agent and account pairs which have a rule.
    pub accounts: Vec<AccountRuleStatus>,
    pub users: Vec<UserRuleStatus>,
}
