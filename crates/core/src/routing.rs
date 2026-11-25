//! Serializable, bounded configuration for an agent's profile route chain.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Maximum number of ordered profile links accepted for one agent route.
pub const MAX_AGENT_ROUTE_LINKS: usize = 16;

/// Selection policy for the first route link of newly claimed tasks.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RouteSelection {
    /// Use the first non-never link in the frozen route.
    #[default]
    Fixed,
    /// Select the least attempted provider among the frozen route links.
    LeastUsed,
    /// Wait until at least one route profile has no active execution, then select the least busy.
    LeastBusy,
    /// Rank eligible route links by configured prices and this agent's measured token mix.
    CostAware,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkMode {
    #[default]
    Auto,
    Ask,
    Never,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AvailabilityMode {
    AlwaysWorks,
    #[default]
    OnlyAvailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HourWindow {
    /// Inclusive start, 0..=23. Overnight windows are supported.
    pub start: u8,
    /// Exclusive end, 0..=23. Equal bounds mean empty, never an accidental all-day grant.
    pub end: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum UsageFilter {
    /// Inclusive maximum. Missing usage cannot satisfy it.
    AtMost(u8),
    /// Inclusive minimum, for explicitly scheduled use of a busy/near-expiry profile.
    AtLeast(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChainLink {
    pub profile_id: Uuid,
    pub mode: LinkMode,
    /// None means no link-level policy; it does not itself grant API use.
    pub api_key_opt_in: Option<bool>,
    pub hours: Option<HourWindow>,
    pub usage: Option<UsageFilter>,
}

impl ChainLink {
    pub fn new(profile_id: Uuid, mode: LinkMode) -> Self {
        Self {
            profile_id,
            mode,
            api_key_opt_in: None,
            hours: None,
            usage: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BotPolicy {
    pub availability: AvailabilityMode,
    /// None means no bot-level API policy. If both policies exist, both must be true.
    pub api_key_opt_in: Option<bool>,
}

impl Default for BotPolicy {
    fn default() -> Self {
        Self {
            availability: AvailabilityMode::OnlyAvailable,
            api_key_opt_in: None,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentRouteConfig {
    /// Empty means the agent's bound primary profile only.
    pub links: Vec<ChainLink>,
    pub policy: BotPolicy,
    /// Selection is explicit and defaults to the configured fixed order.
    #[serde(default)]
    pub selection: RouteSelection,
    pub revision: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_config_json_round_trip_preserves_typed_policy() {
        let config = AgentRouteConfig {
            links: vec![ChainLink {
                profile_id: Uuid::from_u128(1),
                mode: LinkMode::Ask,
                api_key_opt_in: Some(true),
                hours: Some(HourWindow { start: 22, end: 6 }),
                usage: Some(UsageFilter::AtMost(80)),
            }],
            policy: BotPolicy {
                availability: AvailabilityMode::AlwaysWorks,
                api_key_opt_in: Some(false),
            },
            selection: RouteSelection::LeastUsed,
            revision: 4,
        };

        let json = serde_json::to_string(&config).unwrap();
        let decoded: AgentRouteConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, config);
    }

    #[test]
    fn route_config_default_is_primary_only_and_rejects_unknown_fields() {
        let default = AgentRouteConfig::default();
        assert!(default.links.is_empty());
        assert_eq!(default.revision, 0);
        let json = serde_json::to_string(&default).unwrap();
        let decoded: AgentRouteConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, default);
        assert!(serde_json::from_str::<AgentRouteConfig>(
            r#"{"links":[],"policy":{"availability":"only_available","api_key_opt_in":null},"revision":0,"unexpected":true}"#
        )
        .is_err());
    }

    #[test]
    fn legacy_route_snapshot_defaults_to_fixed_selection() {
        let legacy = r#"{"links":[],"policy":{"availability":"only_available","api_key_opt_in":null},"revision":3}"#;
        let parsed: AgentRouteConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.selection, RouteSelection::Fixed);
    }
}
