//! Pure adapter from persisted agent route configuration to a routing decision.
//!
//! Profile availability, login and quota observations are supplied by the caller. In particular,
//! this adapter never infers quota or usage from token counts or execution history.
use botbook_core::routing::AgentRouteConfig;
use botbook_core::{DriverKind, Error, Result, Uuid};
use botbook_drivers::{
    cli_runner::CliLoginStatus,
    router::{self, ProfileRuntime, ProfileSource, QuotaState, RoutingDecision, SkipReason},
    runtime::CliRuntime,
};
use botbook_store::OrgStore;
use std::path::Path;

/// Select a route using an explicit observation snapshot and caller-supplied local hour.
///
/// The result distinguishes execution, approval, defer and unavailable outcomes and retains the
/// router's skip reasons for review. Unknown quota and usage values remain unknown.
pub fn select_agent_route(
    config: &AgentRouteConfig,
    profiles: &[ProfileRuntime],
    current_hour: u8,
) -> RoutingDecision {
    router::decide(config.policy, &config.links, profiles, current_hour)
}

/// Collect only status facts the local server can verify for a frozen route candidate.
/// Provider quota and usage remain unknown unless a future provider-specific observer supplies
/// them; observed execution token counts are deliberately not used as quota percentages.
pub fn observe_route_profiles(
    org: &mut OrgStore,
    task: Uuid,
    config: &AgentRouteConfig,
    primary_profile: Uuid,
    runtime: &CliRuntime,
    data_dir: &Path,
) -> Result<Vec<ProfileRuntime>> {
    let candidates: Vec<Uuid> = if config.links.is_empty() {
        vec![primary_profile]
    } else {
        config.links.iter().map(|link| link.profile_id).collect()
    };
    let mut profiles = Vec::with_capacity(candidates.len());
    for profile_id in candidates {
        let profile = match org.route_profile_for_task(task, profile_id) {
            Ok(profile) => profile,
            Err(Error::Forbidden | Error::NotFound) => continue,
            Err(error) => return Err(error),
        };
        let endpoint_status = if profile.kind == DriverKind::OpenAiEndpoint {
            org.endpoint_route_status_for_task(task, profile_id)?
        } else {
            None
        };
        let source = match profile.kind {
            DriverKind::Mock => ProfileSource::Local,
            DriverKind::OpenAiEndpoint => match endpoint_status {
                Some(status) => match status.source {
                    botbook_core::endpoint::EndpointSource::Local => ProfileSource::Local,
                    botbook_core::endpoint::EndpointSource::ApiKey => ProfileSource::ApiKey,
                },
                None => ProfileSource::Local,
            },
            DriverKind::Acp => ProfileSource::Local,
            kind @ (DriverKind::ClaudeCli | DriverKind::CodexCli) => {
                ProfileSource::SubscriptionCli(kind)
            }
        };
        let mut observed = ProfileRuntime::unobserved(profile_id, source);
        observed.claude_subscription_opt_in = profile.subscription_opt_in;
        match profile.kind {
            DriverKind::Mock => {
                observed.logged_in = true;
                observed.available = true;
                observed.quota = QuotaState::Available;
            }
            DriverKind::OpenAiEndpoint => {
                if let Some(status) = endpoint_status {
                    observed.logged_in = status.enabled;
                    observed.available = status.enabled;
                    observed.api_key_profile_opt_in = status.api_key_opt_in;
                    if status.source == botbook_core::endpoint::EndpointSource::Local {
                        observed.quota = QuotaState::Available;
                    }
                }
            }
            DriverKind::Acp => {
                observed.logged_in = runtime.acp_available();
                observed.available = runtime.acp_available();
            }
            DriverKind::ClaudeCli | DriverKind::CodexCli => {
                if runtime.sandbox_available()
                    && (profile.kind != DriverKind::ClaudeCli || profile.subscription_opt_in)
                {
                    let paths = org.route_profile_paths_for_task(task, profile_id)?;
                    if let Ok(runner) = runtime.runner(
                        data_dir,
                        &profile,
                        paths.home,
                        paths.config,
                        paths.workspace,
                    ) && let Ok(status) = runner.check_status()
                    {
                        apply_login_status(&mut observed, status);
                        observed.available = true;
                    }
                }
            }
        }
        profiles.push(observed);
    }
    Ok(profiles)
}

fn apply_login_status(observed: &mut ProfileRuntime, status: CliLoginStatus) {
    observed.logged_in = status.logged_in && status.subscription;
}

/// Hour windows are evaluated against UTC so the daemon's behavior is independent of host locale.
pub fn current_utc_hour() -> Result<u8> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::InvalidInput)?
        .as_secs();
    Ok(((seconds / 3600) % 24) as u8)
}

/// Retry only when another observation can plausibly change route eligibility. An unknown usage
/// filter has no provider observer in this build, so keep it from pinning a session forever.
pub fn should_defer_route(decision: &RoutingDecision) -> bool {
    decision.skipped.iter().any(|link| {
        matches!(
            link.reason,
            SkipReason::OutsideHourWindow
                | SkipReason::NeedsLogin
                | SkipReason::QuotaExhausted
                | SkipReason::UsageAboveMaximum
                | SkipReason::UsageBelowMinimum
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, Uuid, routing::*};
    use botbook_drivers::router::{
        NoRouteReason, ProfileRuntime, ProfileSource, QuotaState, RoutingAction, SelectedRoute,
        SelectionReason, SkipReason,
    };

    fn observed(id: u128, source: ProfileSource) -> ProfileRuntime {
        ProfileRuntime {
            profile_id: Uuid::from_u128(id),
            source,
            logged_in: true,
            available: true,
            quota: QuotaState::Available,
            usage_percent: Some(10),
            claude_subscription_opt_in: true,
            api_key_profile_opt_in: true,
        }
    }

    fn config(links: Vec<ChainLink>, policy: BotPolicy) -> AgentRouteConfig {
        AgentRouteConfig {
            links,
            policy,
            selection: RouteSelection::Fixed,
            revision: 1,
        }
    }

    #[test]
    fn injected_hour_applies_configured_window_without_reading_clock() {
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let mut windowed = ChainLink::new(first, LinkMode::Auto);
        windowed.hours = Some(HourWindow { start: 9, end: 17 });
        let links = vec![windowed, ChainLink::new(second, LinkMode::Auto)];
        let profiles = [
            observed(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
            observed(2, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
        ];

        let result = select_agent_route(&config(links, BotPolicy::default()), &profiles, 18);
        assert_eq!(
            result.action,
            RoutingAction::Execute(SelectedRoute {
                profile_id: second,
                chain_index: 1,
                source: ProfileSource::SubscriptionCli(DriverKind::CodexCli),
                reason: SelectionReason::SubscriptionAvailable,
            })
        );
        assert_eq!(result.skipped[0].reason, SkipReason::OutsideHourWindow);
    }

    #[test]
    fn unknown_usage_stays_unknown_and_does_not_select_profile() {
        let profile_id = Uuid::from_u128(3);
        let mut profile = observed(3, ProfileSource::SubscriptionCli(DriverKind::ClaudeCli));
        profile.usage_percent = None;
        let mut link = ChainLink::new(profile_id, LinkMode::Auto);
        link.usage = Some(UsageFilter::AtMost(80));

        let result = select_agent_route(&config(vec![link], BotPolicy::default()), &[profile], 12);
        assert_eq!(
            result.action,
            RoutingAction::Defer(NoRouteReason::NoEligibleProfile)
        );
        assert_eq!(result.skipped[0].reason, SkipReason::UsageUnknown);
    }

    #[test]
    fn api_key_route_requires_explicit_consent() {
        let profile_id = Uuid::from_u128(4);
        let profile = observed(4, ProfileSource::ApiKey);
        let link = ChainLink::new(profile_id, LinkMode::Auto);
        let without_consent = select_agent_route(
            &config(vec![link.clone()], BotPolicy::default()),
            std::slice::from_ref(&profile),
            12,
        );
        assert_eq!(
            without_consent.action,
            RoutingAction::Defer(NoRouteReason::NoEligibleProfile)
        );
        assert_eq!(
            without_consent.skipped[0].reason,
            SkipReason::ApiOptInRequired
        );

        let permitted = select_agent_route(
            &config(
                vec![link],
                BotPolicy {
                    availability: AvailabilityMode::OnlyAvailable,
                    api_key_opt_in: Some(true),
                },
            ),
            &[profile],
            12,
        );
        assert!(matches!(permitted.action, RoutingAction::Execute(_)));
    }

    #[test]
    fn ask_requires_approval_and_always_works_reports_unavailable() {
        let profile_id = Uuid::from_u128(5);
        let profile = observed(5, ProfileSource::SubscriptionCli(DriverKind::ClaudeCli));
        let ask = select_agent_route(
            &config(
                vec![ChainLink::new(profile_id, LinkMode::Ask)],
                BotPolicy::default(),
            ),
            std::slice::from_ref(&profile),
            12,
        );
        assert!(matches!(ask.action, RoutingAction::NeedsApproval(_)));

        let no_route = select_agent_route(
            &config(
                Vec::new(),
                BotPolicy {
                    availability: AvailabilityMode::AlwaysWorks,
                    api_key_opt_in: None,
                },
            ),
            &[],
            12,
        );
        assert_eq!(
            no_route.action,
            RoutingAction::Unavailable(NoRouteReason::NoEligibleProfile)
        );
    }

    #[test]
    fn only_potentially_recoverable_policy_results_are_deferred() {
        let profile = observed(6, ProfileSource::Local);
        let mut link = ChainLink::new(profile.profile_id, LinkMode::Auto);
        link.usage = Some(UsageFilter::AtMost(80));
        let unknown_usage = select_agent_route(
            &config(vec![link], BotPolicy::default()),
            &[ProfileRuntime {
                usage_percent: None,
                ..profile.clone()
            }],
            12,
        );
        assert!(!should_defer_route(&unknown_usage));

        let unavailable = select_agent_route(
            &config(
                vec![ChainLink::new(profile.profile_id, LinkMode::Auto)],
                BotPolicy::default(),
            ),
            &[ProfileRuntime {
                available: false,
                ..profile.clone()
            }],
            12,
        );
        assert!(!should_defer_route(&unavailable));

        let mut windowed = ChainLink::new(profile.profile_id, LinkMode::Auto);
        windowed.hours = Some(HourWindow { start: 0, end: 0 });
        let outside_window = select_agent_route(
            &config(vec![windowed], BotPolicy::default()),
            &[profile],
            12,
        );
        assert!(should_defer_route(&outside_window));
    }
}
