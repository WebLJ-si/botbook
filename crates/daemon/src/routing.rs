//! Pure adapter from persisted agent route configuration to a routing decision.
//!
//! Profile availability, login and quota observations are supplied by the caller. In particular,
//! this adapter never infers quota or usage from token counts or execution history.
use botbook_core::routing::AgentRouteConfig;
use botbook_core::{DriverKind, Error, Result, Uuid};
use botbook_drivers::{
    cli_runner::CliLoginStatus,
    router::{
        self, ProfileRuntime, ProfileSource, QuotaState, RoutingAction, RoutingDecision, SkipReason,
    },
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

/// Profiles which could not be observed, with the reason.
pub type Unsettled = Vec<(Uuid, Error)>;

/// Collect only status facts the local server can verify for a frozen route candidate.
/// Provider quota and usage remain unknown unless a future provider-specific observer supplies
/// them; observed execution token counts are deliberately not used as quota percentages.
/// The second list names profiles which could not be observed for a passing reason: busy, or a
/// status check which failed.
pub fn observe_route_profiles(
    org: &mut OrgStore,
    task: Uuid,
    config: &AgentRouteConfig,
    primary_profile: Uuid,
    runtime: &CliRuntime,
    data_dir: &Path,
) -> Result<(Vec<ProfileRuntime>, Unsettled)> {
    let mut unsettled = Vec::new();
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
            kind @ (DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli) => {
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
            DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli => {
                if runtime.sandbox_available()
                    && (profile.kind != DriverKind::ClaudeCli || profile.subscription_opt_in)
                {
                    let paths = org.route_profile_paths_for_task(task, profile_id)?;
                    let status = runtime
                        .runner(
                            data_dir,
                            &profile,
                            paths.home,
                            paths.config,
                            paths.workspace,
                        )
                        .and_then(|runner| runner.check_status());
                    match status {
                        Ok(status) => {
                            apply_login_status(&mut observed, status);
                            observed.available = true;
                        }
                        Err(Error::ServiceStopping) => return Err(Error::ServiceStopping),
                        Err(error) => unsettled.push((profile_id, error)),
                    }
                } else if !runtime.sandbox_available()
                    && botbook_drivers::k3s_cli_sandbox::is_available()
                    && matches!(
                        profile.kind,
                        DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli
                    )
                {
                    let paths = org.route_profile_paths_for_task(task, profile_id)?;
                    if botbook_drivers::k3s_cli_sandbox::ensure_subscription_credentials(
                        profile.kind,
                        &paths.config,
                    )
                    .is_ok()
                        && botbook_drivers::k3s_cli_sandbox::has_saved_credentials(
                            profile.kind,
                            &paths.home,
                            &paths.config,
                        )
                    {
                        observed.logged_in = true;
                        observed.available = true;
                    }
                }
            }
        }
        profiles.push(observed);
    }
    Ok((profiles, unsettled))
}

/// Set when nothing can run now and a candidate was skipped as unavailable only for a passing
/// reason. A busy profile is reported before a failed status check.
pub fn temporary_obstacle<'a>(
    decision: &RoutingDecision,
    unsettled: &'a [(Uuid, Error)],
) -> Option<&'a Error> {
    if matches!(
        decision.action,
        RoutingAction::Execute(_) | RoutingAction::NeedsApproval(_)
    ) {
        return None;
    }
    let mut errors = unsettled
        .iter()
        .filter(|(profile, _)| {
            decision
                .skipped
                .iter()
                .any(|link| link.profile_id == *profile && link.reason == SkipReason::Unavailable)
        })
        .map(|(_, error)| error);
    let first = errors.next()?;
    if matches!(first, Error::ProfileBusy) {
        return Some(first);
    }
    Some(
        errors
            .find(|error| matches!(error, Error::ProfileBusy))
            .unwrap_or(first),
    )
}

fn apply_login_status(observed: &mut ProfileRuntime, status: CliLoginStatus) {
    observed.logged_in = status.logged_in && status.subscription;
}

/// Hour windows are evaluated against UTC so the daemon's behavior is independent of host locale.
pub fn current_utc_hour() -> Result<u8> {
    utc_hour_at(utc_now_seconds()?)
}

/// Return the UTC hour represented by a nonnegative Unix timestamp.
pub fn utc_hour_at(seconds: i64) -> Result<u8> {
    if seconds < 0 {
        return Err(Error::InvalidInput);
    }
    Ok(((seconds / 3600) % 24) as u8)
}

/// Current Unix time, used with UTC routing windows and persisted retry timestamps.
pub fn utc_now_seconds() -> Result<i64> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::InvalidInput)?
        .as_secs();
    i64::try_from(seconds).map_err(|_| Error::InvalidInput)
}

/// Return the earliest next opening only when every considered candidate is blocked by an hour
/// window. Any login, quota, usage, consent, or availability uncertainty keeps the shorter retry.
/// `now` is a Unix timestamp in seconds; configured windows are interpreted as UTC.
pub fn next_window_wake_at(
    config: &AgentRouteConfig,
    decision: &RoutingDecision,
    now: i64,
) -> Option<i64> {
    if now < 0
        || !matches!(decision.action, RoutingAction::Defer(_))
        || decision.skipped.is_empty()
        || !decision
            .skipped
            .iter()
            .any(|skip| skip.reason == SkipReason::OutsideHourWindow)
        || decision.skipped.iter().any(|skip| {
            !matches!(
                skip.reason,
                SkipReason::OutsideHourWindow | SkipReason::Never
            )
        })
    {
        return None;
    }

    let current_hour = u8::try_from((now / 3600) % 24).ok()?;
    let mut earliest = None;
    for link in config
        .links
        .iter()
        .filter(|link| link.mode != botbook_core::routing::LinkMode::Never)
    {
        let window = link.hours?;
        if window.start > 23 || window.end > 23 || window.start == window.end {
            return None;
        }
        let hours_until_open = if window.start < window.end {
            if current_hour < window.start {
                i64::from(window.start - current_hour)
            } else {
                24 - i64::from(current_hour) + i64::from(window.start)
            }
        } else if current_hour < window.end {
            // This branch cannot be outside an overnight window, but keeps arithmetic explicit.
            0
        } else if current_hour < window.start {
            i64::from(window.start - current_hour)
        } else {
            24 - i64::from(current_hour) + i64::from(window.start)
        };
        if hours_until_open <= 0 {
            return None;
        }
        let day_start = now - now.rem_euclid(3600);
        let opening = day_start.checked_add(hours_until_open.checked_mul(3600)?)?;
        earliest = Some(earliest.map_or(opening, |value: i64| value.min(opening)));
    }
    earliest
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
    fn a_busy_or_unreadable_profile_only_delays_a_route_with_nothing_else_to_run() {
        let mut unseen = observed(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli));
        unseen.available = false;
        let other = observed(2, ProfileSource::Local);
        let link = |profile: &ProfileRuntime| ChainLink::new(profile.profile_id, LinkMode::Auto);
        let mut config = AgentRouteConfig {
            links: vec![link(&unseen)],
            ..Default::default()
        };
        let unsettled = vec![(unseen.profile_id, Error::ProfileBusy)];
        let decision = select_agent_route(&config, std::slice::from_ref(&unseen), 12);
        assert!(matches!(
            temporary_obstacle(&decision, &unsettled),
            Some(Error::ProfileBusy)
        ));
        assert!(temporary_obstacle(&decision, &[]).is_none());
        config.links.push(link(&other));
        let decision = select_agent_route(&config, &[unseen.clone(), other], 12);
        assert!(temporary_obstacle(&decision, &unsettled).is_none());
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

    #[test]
    fn next_window_wake_handles_daytime_overnight_and_fallback_windows() {
        const HOUR: i64 = 3600;
        const DAY: i64 = 24 * HOUR;
        let profile = observed(10, ProfileSource::Local);
        let decision = |links: Vec<ChainLink>, hour| {
            select_agent_route(
                &config(links.clone(), BotPolicy::default()),
                std::slice::from_ref(&profile),
                hour,
            )
        };

        let mut daytime = ChainLink::new(profile.profile_id, LinkMode::Auto);
        daytime.hours = Some(HourWindow { start: 9, end: 17 });
        let now = 3 * DAY + 18 * HOUR + 20 * 60;
        let blocked = decision(vec![daytime.clone()], 18);
        assert_eq!(
            next_window_wake_at(&config(vec![daytime], BotPolicy::default()), &blocked, now),
            Some(4 * DAY + 9 * HOUR)
        );

        let mut overnight = ChainLink::new(profile.profile_id, LinkMode::Auto);
        overnight.hours = Some(HourWindow { start: 22, end: 6 });
        let blocked = decision(vec![overnight.clone()], 12);
        assert_eq!(
            next_window_wake_at(
                &config(vec![overnight.clone()], BotPolicy::default()),
                &blocked,
                3 * DAY + 12 * HOUR
            ),
            Some(3 * DAY + 22 * HOUR)
        );

        let boundary = 3 * DAY + 22 * HOUR;
        let before_boundary = boundary - 1;
        let blocked = decision(vec![overnight.clone()], 21);
        assert_eq!(utc_hour_at(before_boundary).unwrap(), 21);
        assert_eq!(utc_hour_at(boundary).unwrap(), 22);
        assert_eq!(
            next_window_wake_at(
                &config(vec![overnight], BotPolicy::default()),
                &blocked,
                before_boundary
            ),
            Some(boundary)
        );

        let mut never = ChainLink::new(Uuid::from_u128(11), LinkMode::Never);
        never.hours = Some(HourWindow { start: 0, end: 0 });
        let mut second = ChainLink::new(profile.profile_id, LinkMode::Auto);
        second.hours = Some(HourWindow { start: 22, end: 23 });
        let blocked = decision(vec![never.clone(), second.clone()], 18);
        assert_eq!(
            next_window_wake_at(
                &config(vec![never, second], BotPolicy::default()),
                &blocked,
                3 * DAY + 18 * HOUR
            ),
            Some(3 * DAY + 22 * HOUR)
        );
    }

    #[test]
    fn no_exact_wake_for_empty_or_mixed_recoverable_windows() {
        const HOUR: i64 = 3600;
        let profile = observed(12, ProfileSource::Local);
        let mut empty = ChainLink::new(profile.profile_id, LinkMode::Auto);
        empty.hours = Some(HourWindow { start: 8, end: 8 });
        let blocked = select_agent_route(
            &config(vec![empty.clone()], BotPolicy::default()),
            std::slice::from_ref(&profile),
            12,
        );
        assert_eq!(
            next_window_wake_at(
                &config(vec![empty], BotPolicy::default()),
                &blocked,
                12 * HOUR
            ),
            None
        );

        let mut windowed = ChainLink::new(profile.profile_id, LinkMode::Auto);
        windowed.hours = Some(HourWindow { start: 9, end: 17 });
        let login_profile = observed(13, ProfileSource::Local);
        let login_link = ChainLink::new(login_profile.profile_id, LinkMode::Auto);
        let mixed_profiles = [
            profile.clone(),
            ProfileRuntime {
                logged_in: false,
                ..login_profile
            },
        ];
        let blocked = select_agent_route(
            &config(vec![windowed.clone(), login_link], BotPolicy::default()),
            &mixed_profiles,
            18,
        );
        assert_eq!(
            next_window_wake_at(
                &config(vec![windowed], BotPolicy::default()),
                &blocked,
                18 * HOUR
            ),
            None
        );
    }
}
