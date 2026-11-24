//! Deterministic routing policy only: this module never executes a driver or handles credentials.
//!
//! Manual order is retained among non-API paths (including local models) and among API paths.
//! API paths are considered only after every non-API path: subscriptions therefore precede API
//! keys without silently changing the caller's chosen order between subscription and local models.
//! An eligible `Ask` link stops routing with `NeedsApproval`; it never authorizes execution.
use botbook_core::{DriverKind, Uuid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkMode {
    Auto,
    Ask,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvailabilityMode {
    AlwaysWorks,
    OnlyAvailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSource {
    SubscriptionCli(DriverKind),
    ApiKey,
    Local,
}

/// Available is an explicit positive signal, not an inference from missing usage data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaState {
    Available,
    Exhausted,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileRuntime {
    pub profile_id: Uuid,
    pub source: ProfileSource,
    /// For a local/no-auth backend, the observer explicitly sets this true when ready.
    pub logged_in: bool,
    pub available: bool,
    pub quota: QuotaState,
    pub usage_percent: Option<u8>,
    /// The project requires explicit per-profile Claude subscription consent, off by default.
    pub claude_subscription_opt_in: bool,
}

impl ProfileRuntime {
    /// An unobserved profile is unavailable and has unknown quota until explicitly updated.
    pub fn unobserved(profile_id: Uuid, source: ProfileSource) -> Self {
        Self {
            profile_id,
            source,
            logged_in: false,
            available: false,
            quota: QuotaState::Unknown,
            usage_percent: None,
            claude_subscription_opt_in: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourWindow {
    /// Inclusive start, 0..=23. Overnight windows are supported.
    pub start: u8,
    /// Exclusive end, 0..=23. Equal bounds mean empty, never an accidental all-day grant.
    pub end: u8,
}

impl HourWindow {
    fn contains(self, hour: u8) -> Option<bool> {
        if self.start > 23 || self.end > 23 {
            return None;
        }
        Some(if self.start < self.end {
            hour >= self.start && hour < self.end
        } else if self.start > self.end {
            hour >= self.start || hour < self.end
        } else {
            false
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageFilter {
    /// Inclusive maximum. Missing usage cannot satisfy it.
    AtMost(u8),
    /// Inclusive minimum, for explicitly scheduled use of a busy/near-expiry profile.
    AtLeast(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionReason {
    SubscriptionAvailable,
    LocalAvailable,
    ExplicitApiFallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedRoute {
    pub profile_id: Uuid,
    pub chain_index: usize,
    pub source: ProfileSource,
    pub reason: SelectionReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRouteReason {
    NoEligibleProfile,
    InvalidCurrentHour,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutingAction {
    Execute(SelectedRoute),
    NeedsApproval(SelectedRoute),
    Defer(NoRouteReason),
    Unavailable(NoRouteReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    Never,
    MissingProfile,
    AmbiguousProfile,
    InvalidSubscriptionDriver,
    ClaudeSubscriptionOptInRequired,
    ApiOptInRequired,
    BotApiDisabled,
    LinkApiDisabled,
    InvalidHourWindow,
    OutsideHourWindow,
    Unavailable,
    NeedsLogin,
    InvalidUsagePercent,
    QuotaExhausted,
    QuotaUnknown,
    InvalidUsageFilter,
    UsageUnknown,
    UsageAboveMaximum,
    UsageBelowMinimum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkippedLink {
    pub chain_index: usize,
    pub profile_id: Uuid,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingDecision {
    pub action: RoutingAction,
    /// In actual consideration order; original chain indices remain available to explain priority.
    pub skipped: Vec<SkippedLink>,
}

enum Observation<'a> {
    Missing,
    Ambiguous,
    Known(&'a ProfileRuntime),
}

fn observation(profiles: &[ProfileRuntime], id: Uuid) -> Observation<'_> {
    let mut matches = profiles.iter().filter(|profile| profile.profile_id == id);
    let Some(first) = matches.next() else {
        return Observation::Missing;
    };
    if matches.next().is_some() {
        Observation::Ambiguous
    } else {
        Observation::Known(first)
    }
}

fn api_consent(bot: Option<bool>, link: Option<bool>) -> Option<SkipReason> {
    match (bot, link) {
        (Some(false), _) => Some(SkipReason::BotApiDisabled),
        (_, Some(false)) => Some(SkipReason::LinkApiDisabled),
        (Some(true), _) | (_, Some(true)) => None,
        (None, None) => Some(SkipReason::ApiOptInRequired),
    }
}

fn blocked(
    link: &ChainLink,
    profile: &ProfileRuntime,
    bot: BotPolicy,
    hour: u8,
) -> Option<SkipReason> {
    match profile.source {
        ProfileSource::SubscriptionCli(DriverKind::Mock | DriverKind::OpenAiEndpoint) => {
            return Some(SkipReason::InvalidSubscriptionDriver);
        }
        ProfileSource::SubscriptionCli(DriverKind::ClaudeCli)
            if !profile.claude_subscription_opt_in =>
        {
            return Some(SkipReason::ClaudeSubscriptionOptInRequired);
        }
        ProfileSource::ApiKey => {
            if let Some(reason) = api_consent(bot.api_key_opt_in, link.api_key_opt_in) {
                return Some(reason);
            }
        }
        _ => {}
    }
    if let Some(window) = link.hours {
        match window.contains(hour) {
            None => return Some(SkipReason::InvalidHourWindow),
            Some(false) => return Some(SkipReason::OutsideHourWindow),
            Some(true) => {}
        }
    }
    if !profile.available {
        return Some(SkipReason::Unavailable);
    }
    if !profile.logged_in {
        return Some(SkipReason::NeedsLogin);
    }
    if profile.usage_percent.is_some_and(|usage| usage > 100) {
        return Some(SkipReason::InvalidUsagePercent);
    }
    if profile.quota == QuotaState::Exhausted || profile.usage_percent == Some(100) {
        return Some(SkipReason::QuotaExhausted);
    }
    if profile.quota == QuotaState::Unknown {
        return Some(SkipReason::QuotaUnknown);
    }
    if let Some(filter) = link.usage {
        let threshold = match filter {
            UsageFilter::AtMost(threshold) | UsageFilter::AtLeast(threshold) => threshold,
        };
        if threshold > 100 {
            return Some(SkipReason::InvalidUsageFilter);
        }
        let Some(usage) = profile.usage_percent else {
            return Some(SkipReason::UsageUnknown);
        };
        match filter {
            UsageFilter::AtMost(maximum) if usage > maximum => {
                return Some(SkipReason::UsageAboveMaximum);
            }
            UsageFilter::AtLeast(minimum) if usage < minimum => {
                return Some(SkipReason::UsageBelowMinimum);
            }
            _ => {}
        }
    }
    None
}

/// Decide from the caller's observed snapshot. No clock, account lookup, execution or fallback is faked.
pub fn decide(
    bot: BotPolicy,
    links: &[ChainLink],
    profiles: &[ProfileRuntime],
    current_hour: u8,
) -> RoutingDecision {
    let mut skipped = Vec::new();
    if current_hour > 23 {
        return RoutingDecision {
            action: RoutingAction::Unavailable(NoRouteReason::InvalidCurrentHour),
            skipped,
        };
    }
    for api_pass in [false, true] {
        for (chain_index, link) in links.iter().enumerate() {
            let observed = observation(profiles, link.profile_id);
            let is_api = matches!(&observed, Observation::Known(profile) if profile.source == ProfileSource::ApiKey);
            if is_api != api_pass {
                continue;
            }
            let reason = if link.mode == LinkMode::Never {
                Some(SkipReason::Never)
            } else {
                match observed {
                    Observation::Missing => Some(SkipReason::MissingProfile),
                    Observation::Ambiguous => Some(SkipReason::AmbiguousProfile),
                    Observation::Known(profile) => blocked(link, profile, bot, current_hour),
                }
            };
            if let Some(reason) = reason {
                skipped.push(SkippedLink {
                    chain_index,
                    profile_id: link.profile_id,
                    reason,
                });
                continue;
            }
            let Observation::Known(profile) = observed else {
                // Missing/ambiguous states already emitted their skip above.
                continue;
            };
            let reason = match profile.source {
                ProfileSource::SubscriptionCli(_) => SelectionReason::SubscriptionAvailable,
                ProfileSource::Local => SelectionReason::LocalAvailable,
                ProfileSource::ApiKey => SelectionReason::ExplicitApiFallback,
            };
            let route = SelectedRoute {
                profile_id: profile.profile_id,
                chain_index,
                source: profile.source,
                reason,
            };
            return RoutingDecision {
                action: match link.mode {
                    LinkMode::Auto => RoutingAction::Execute(route),
                    LinkMode::Ask => RoutingAction::NeedsApproval(route),
                    LinkMode::Never => continue,
                },
                skipped,
            };
        }
    }
    RoutingDecision {
        action: match bot.availability {
            AvailabilityMode::AlwaysWorks => {
                RoutingAction::Unavailable(NoRouteReason::NoEligibleProfile)
            }
            AvailabilityMode::OnlyAvailable => {
                RoutingAction::Defer(NoRouteReason::NoEligibleProfile)
            }
        },
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(id: u128, source: ProfileSource) -> ProfileRuntime {
        ProfileRuntime {
            profile_id: Uuid::from_u128(id),
            source,
            logged_in: true,
            available: true,
            quota: QuotaState::Available,
            usage_percent: Some(10),
            claude_subscription_opt_in: true,
        }
    }
    fn automatic(profile: &ProfileRuntime) -> ChainLink {
        ChainLink::new(profile.profile_id, LinkMode::Auto)
    }
    fn chosen(decision: &RoutingDecision) -> Uuid {
        match decision.action {
            RoutingAction::Execute(route) | RoutingAction::NeedsApproval(route) => route.profile_id,
            _ => panic!("expected a chosen route"),
        }
    }

    #[test]
    fn quota_fallback_skips_exhausted_unlogged_and_unavailable_in_manual_order() {
        let mut profiles = vec![
            ready(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
            ready(2, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
            ready(3, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
            ready(4, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
        ];
        profiles[0].quota = QuotaState::Exhausted;
        profiles[1].logged_in = false;
        profiles[2].available = false;
        let links = profiles.iter().map(automatic).collect::<Vec<_>>();
        let decision = decide(BotPolicy::default(), &links, &profiles, 12);
        assert_eq!(chosen(&decision), profiles[3].profile_id);
        assert_eq!(
            decision
                .skipped
                .iter()
                .map(|skip| (skip.chain_index, skip.reason))
                .collect::<Vec<_>>(),
            vec![
                (0, SkipReason::QuotaExhausted),
                (1, SkipReason::NeedsLogin),
                (2, SkipReason::Unavailable)
            ]
        );
    }

    #[test]
    fn subscriptions_precede_an_earlier_explicitly_opted_in_api_link() {
        let profiles = vec![
            ready(1, ProfileSource::ApiKey),
            ready(2, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
        ];
        let mut links = profiles.iter().map(automatic).collect::<Vec<_>>();
        links[0].api_key_opt_in = Some(true);
        let decision = decide(
            BotPolicy {
                availability: AvailabilityMode::AlwaysWorks,
                api_key_opt_in: Some(true),
            },
            &links,
            &profiles,
            12,
        );
        assert_eq!(chosen(&decision), profiles[1].profile_id);
        assert!(matches!(
            decision.action,
            RoutingAction::Execute(SelectedRoute {
                reason: SelectionReason::SubscriptionAvailable,
                chain_index: 1,
                ..
            })
        ));
    }

    #[test]
    fn api_consent_truth_table_requires_every_existing_policy_to_agree() {
        let profile = ready(1, ProfileSource::ApiKey);
        for (bot, link, permitted) in [
            (None, None, false),
            (Some(false), None, false),
            (None, Some(false), false),
            (Some(true), None, true),
            (None, Some(true), true),
            (Some(true), Some(true), true),
            (Some(false), Some(true), false),
            (Some(true), Some(false), false),
            (Some(false), Some(false), false),
        ] {
            let mut candidate = automatic(&profile);
            candidate.api_key_opt_in = link;
            let decision = decide(
                BotPolicy {
                    availability: AvailabilityMode::AlwaysWorks,
                    api_key_opt_in: bot,
                },
                &[candidate],
                std::slice::from_ref(&profile),
                12,
            );
            assert_eq!(
                matches!(decision.action, RoutingAction::Execute(_)),
                permitted,
                "bot={bot:?}, link={link:?}"
            );
        }
    }

    #[test]
    fn ask_requires_approval_and_never_cannot_be_selected() {
        let profiles = [
            ready(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli)),
            ready(2, ProfileSource::ApiKey),
        ];
        let mut api = automatic(&profiles[1]);
        api.api_key_opt_in = Some(true);
        let ask = ChainLink::new(profiles[0].profile_id, LinkMode::Ask);
        let decision = decide(BotPolicy::default(), &[ask, api.clone()], &profiles, 12);
        assert!(
            matches!(decision.action, RoutingAction::NeedsApproval(route) if route.profile_id==profiles[0].profile_id)
        );
        let never = ChainLink::new(profiles[0].profile_id, LinkMode::Never);
        let decision = decide(BotPolicy::default(), &[never, api], &profiles, 12);
        assert!(
            matches!(decision.action, RoutingAction::Execute(route) if route.profile_id==profiles[1].profile_id)
        );
        assert_eq!(decision.skipped[0].reason, SkipReason::Never);
    }

    #[test]
    fn time_window_wraparound_is_inclusive_start_exclusive_end_and_equal_is_empty() {
        let profile = ready(1, ProfileSource::Local);
        let mut link = automatic(&profile);
        link.hours = Some(HourWindow { start: 22, end: 6 });
        for (hour, available) in [
            (0, true),
            (5, true),
            (6, false),
            (21, false),
            (22, true),
            (23, true),
        ] {
            let decision = decide(
                BotPolicy::default(),
                std::slice::from_ref(&link),
                std::slice::from_ref(&profile),
                hour,
            );
            assert_eq!(
                matches!(decision.action, RoutingAction::Execute(_)),
                available,
                "hour={hour}"
            );
        }
        link.hours = Some(HourWindow { start: 8, end: 8 });
        assert_eq!(
            decide(BotPolicy::default(), &[link], &[profile], 8).skipped[0].reason,
            SkipReason::OutsideHourWindow
        );
    }

    #[test]
    fn unknown_quota_and_unknown_usage_are_not_treated_as_spare_quota() {
        let mut profile = ready(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli));
        profile.quota = QuotaState::Unknown;
        profile.usage_percent = None;
        let mut link = automatic(&profile);
        let decision = decide(
            BotPolicy::default(),
            std::slice::from_ref(&link),
            std::slice::from_ref(&profile),
            12,
        );
        assert_eq!(decision.skipped[0].reason, SkipReason::QuotaUnknown);
        profile.quota = QuotaState::Available; // An independent observer explicitly confirmed availability.
        assert!(matches!(
            decide(
                BotPolicy::default(),
                std::slice::from_ref(&link),
                std::slice::from_ref(&profile),
                12
            )
            .action,
            RoutingAction::Execute(_)
        ));
        link.usage = Some(UsageFilter::AtMost(90));
        assert_eq!(
            decide(BotPolicy::default(), &[link], &[profile], 12).skipped[0].reason,
            SkipReason::UsageUnknown
        );
    }

    #[test]
    fn usage_filters_are_inclusive_and_invalid_or_saturated_usage_is_rejected() {
        let mut profile = ready(1, ProfileSource::Local);
        profile.usage_percent = Some(50);
        for (filter, expected) in [
            (UsageFilter::AtMost(50), None),
            (UsageFilter::AtLeast(50), None),
            (UsageFilter::AtMost(49), Some(SkipReason::UsageAboveMaximum)),
            (
                UsageFilter::AtLeast(51),
                Some(SkipReason::UsageBelowMinimum),
            ),
            (
                UsageFilter::AtMost(101),
                Some(SkipReason::InvalidUsageFilter),
            ),
        ] {
            let mut link = automatic(&profile);
            link.usage = Some(filter);
            let decision = decide(
                BotPolicy::default(),
                &[link],
                std::slice::from_ref(&profile),
                12,
            );
            assert_eq!(decision.skipped.first().map(|skip| skip.reason), expected);
        }
        profile.usage_percent = Some(100);
        assert_eq!(
            decide(
                BotPolicy::default(),
                &[automatic(&profile)],
                std::slice::from_ref(&profile),
                12
            )
            .skipped[0]
                .reason,
            SkipReason::QuotaExhausted
        );
        profile.usage_percent = Some(101);
        assert_eq!(
            decide(BotPolicy::default(), &[automatic(&profile)], &[profile], 12).skipped[0].reason,
            SkipReason::InvalidUsagePercent
        );
    }

    #[test]
    fn no_route_defers_only_available_but_never_fakes_always_works() {
        let mut profile = ready(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli));
        profile.quota = QuotaState::Exhausted;
        let links = [automatic(&profile)];
        assert!(matches!(
            decide(
                BotPolicy::default(),
                &links,
                std::slice::from_ref(&profile),
                12
            )
            .action,
            RoutingAction::Defer(NoRouteReason::NoEligibleProfile)
        ));
        assert!(matches!(
            decide(
                BotPolicy {
                    availability: AvailabilityMode::AlwaysWorks,
                    api_key_opt_in: Some(true)
                },
                &links,
                &[profile],
                12
            )
            .action,
            RoutingAction::Unavailable(NoRouteReason::NoEligibleProfile)
        ));
        assert!(matches!(
            decide(BotPolicy::default(), &[], &[], 12).action,
            RoutingAction::Defer(_)
        ));
    }

    #[test]
    fn always_works_uses_permitted_api_only_after_subscription_exhaustion() {
        let mut subscription = ready(1, ProfileSource::SubscriptionCli(DriverKind::CodexCli));
        subscription.quota = QuotaState::Exhausted;
        let api = ready(2, ProfileSource::ApiKey);
        let mut api_link = automatic(&api);
        api_link.api_key_opt_in = Some(true);
        let decision = decide(
            BotPolicy {
                availability: AvailabilityMode::AlwaysWorks,
                api_key_opt_in: Some(true),
            },
            &[api_link, automatic(&subscription)],
            &[api, subscription],
            12,
        );
        assert!(matches!(
            decision.action,
            RoutingAction::Execute(SelectedRoute {
                reason: SelectionReason::ExplicitApiFallback,
                ..
            })
        ));
        assert_eq!(decision.skipped[0].chain_index, 1);
        assert_eq!(decision.skipped[0].reason, SkipReason::QuotaExhausted);
    }

    #[test]
    fn claude_consent_and_invalid_subscription_driver_are_explicit_blocks() {
        let mut claude = ready(1, ProfileSource::SubscriptionCli(DriverKind::ClaudeCli));
        claude.claude_subscription_opt_in = false;
        assert_eq!(
            decide(BotPolicy::default(), &[automatic(&claude)], &[claude], 12).skipped[0].reason,
            SkipReason::ClaudeSubscriptionOptInRequired
        );
        let mock = ready(2, ProfileSource::SubscriptionCli(DriverKind::Mock));
        assert_eq!(
            decide(BotPolicy::default(), &[automatic(&mock)], &[mock], 12).skipped[0].reason,
            SkipReason::InvalidSubscriptionDriver
        );
    }

    #[test]
    fn missing_ambiguous_and_invalid_clock_inputs_do_not_select_a_profile() {
        let profile = ready(1, ProfileSource::Local);
        let link = automatic(&profile);
        assert_eq!(
            decide(BotPolicy::default(), std::slice::from_ref(&link), &[], 12).skipped[0].reason,
            SkipReason::MissingProfile
        );
        assert_eq!(
            decide(
                BotPolicy::default(),
                std::slice::from_ref(&link),
                &[profile.clone(), profile],
                12
            )
            .skipped[0]
                .reason,
            SkipReason::AmbiguousProfile
        );
        assert!(matches!(
            decide(BotPolicy::default(), &[link], &[], 24).action,
            RoutingAction::Unavailable(NoRouteReason::InvalidCurrentHour)
        ));
    }
}
