//! Pure, default-deny policy boundary for a future Discord command adapter.
//!
//! It accepts only verified Discord identifiers. It carries no request text,
//! Botbook principal, token, endpoint, persistence, or dispatch operation.
use crate::Uuid;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroU64;
use std::str::FromStr;
use thiserror::Error;

const MAX_SNOWFLAKE_DIGITS: usize = 20;
const MAX_CHANNEL_BINDINGS: usize = 64;
const MAX_ALLOWED_MEMBERS_PER_CHANNEL: usize = 128;

/// Canonical nonzero decimal Discord snowflake, parsed without JSON-number
/// precision loss. Construction is restricted to the validating parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiscordSnowflake(NonZeroU64);

impl DiscordSnowflake {
    pub fn parse(value: &str) -> Result<Self, DiscordPolicyError> {
        if value.is_empty()
            || value.len() > MAX_SNOWFLAKE_DIGITS
            || !value.is_ascii()
            || !value.bytes().all(|byte| byte.is_ascii_digit())
            || (value.len() > 1 && value.starts_with('0'))
        {
            return Err(DiscordPolicyError::InvalidSnowflake);
        }
        let parsed = value
            .parse::<u64>()
            .map_err(|_| DiscordPolicyError::InvalidSnowflake)?;
        NonZeroU64::new(parsed)
            .map(Self)
            .ok_or(DiscordPolicyError::InvalidSnowflake)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

impl FromStr for DiscordSnowflake {
    type Err = DiscordPolicyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for DiscordSnowflake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

/// Trusted explicit binding for one Discord app/guild/channel triple. The
/// caller must construct these only from owner/admin-authorized configuration;
/// this pure type does not itself perform that authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordChannelBinding {
    application_id: DiscordSnowflake,
    guild_id: DiscordSnowflake,
    channel_id: DiscordSnowflake,
    target: DiscordTaskTarget,
    allowed_members: BTreeSet<DiscordSnowflake>,
}

impl DiscordChannelBinding {
    pub fn new(
        application_id: DiscordSnowflake,
        guild_id: DiscordSnowflake,
        channel_id: DiscordSnowflake,
        target: DiscordTaskTarget,
        allowed_members: impl IntoIterator<Item = DiscordSnowflake>,
    ) -> Result<Self, DiscordPolicyError> {
        let mut members = BTreeSet::new();
        for member in allowed_members {
            if !members.insert(member) {
                return Err(DiscordPolicyError::DuplicateMember);
            }
            if members.len() > MAX_ALLOWED_MEMBERS_PER_CHANNEL {
                return Err(DiscordPolicyError::TooManyMembers);
            }
        }
        Ok(Self {
            application_id,
            guild_id,
            channel_id,
            target,
            allowed_members: members,
        })
    }
}

/// Fixed Botbook destination selected by trusted configuration, not by an
/// interaction. This is inert metadata, not an authenticated principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscordTaskTarget {
    organization_id: Uuid,
    room_id: Uuid,
    agent_id: Uuid,
}

impl DiscordTaskTarget {
    pub fn new(organization_id: Uuid, room_id: Uuid, agent_id: Uuid) -> Self {
        Self {
            organization_id,
            room_id,
            agent_id,
        }
    }
}

/// Minimal identity/context from a signature-verified, strictly decoded
/// application-command interaction. No free-text command value is represented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscordCommandContext {
    pub application_id: DiscordSnowflake,
    pub guild_id: Option<DiscordSnowflake>,
    pub channel_id: Option<DiscordSnowflake>,
    pub member_id: DiscordSnowflake,
}

/// First-version admission mode is closed: there is no auto-execution variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscordTaskAdmission {
    ApprovalRequired,
}

/// Narrow result for a future adapter. It contains no Botbook user/principal,
/// credentials, interaction token, task text, or caller-selected route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscordDispatchAuthorization {
    organization_id: Uuid,
    room_id: Uuid,
    agent_id: Uuid,
    discord_member_id: DiscordSnowflake,
    admission: DiscordTaskAdmission,
}

impl DiscordDispatchAuthorization {
    pub fn organization_id(self) -> Uuid {
        self.organization_id
    }

    pub fn room_id(self) -> Uuid {
        self.room_id
    }

    pub fn agent_id(self) -> Uuid {
        self.agent_id
    }

    pub fn discord_member_id(self) -> DiscordSnowflake {
        self.discord_member_id
    }

    pub fn admission(self) -> DiscordTaskAdmission {
        self.admission
    }
}

/// Pure allowlist resolver. `Default` has no bindings and is disabled. Calling
/// `configured` is an explicit opt-in performed by a future trusted config/API
/// layer; it does not implement or imply that admin authorization itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscordTaskPolicy {
    enabled: bool,
    bindings:
        BTreeMap<(DiscordSnowflake, DiscordSnowflake, DiscordSnowflake), DiscordChannelBinding>,
}

impl DiscordTaskPolicy {
    pub fn configured(
        bindings: impl IntoIterator<Item = DiscordChannelBinding>,
    ) -> Result<Self, DiscordPolicyError> {
        let mut configured = BTreeMap::new();
        let mut organization_by_guild = BTreeMap::new();
        for binding in bindings {
            let guild_key = (binding.application_id, binding.guild_id);
            if let Some(existing_org) = organization_by_guild.get(&guild_key)
                && *existing_org != binding.target.organization_id
            {
                return Err(DiscordPolicyError::GuildOrganizationConflict);
            }
            organization_by_guild.insert(guild_key, binding.target.organization_id);

            let channel_key = (binding.application_id, binding.guild_id, binding.channel_id);
            if configured.insert(channel_key, binding).is_some() {
                return Err(DiscordPolicyError::DuplicateChannelBinding);
            }
            if configured.len() > MAX_CHANNEL_BINDINGS {
                return Err(DiscordPolicyError::TooManyChannelBindings);
            }
        }
        Ok(Self {
            enabled: true,
            bindings: configured,
        })
    }

    pub fn authorize(
        &self,
        context: DiscordCommandContext,
    ) -> Result<DiscordDispatchAuthorization, DiscordPolicyError> {
        if !self.enabled {
            return Err(DiscordPolicyError::Disabled);
        }
        let guild_id = context
            .guild_id
            .ok_or(DiscordPolicyError::DirectMessagesUnsupported)?;
        let channel_id = context
            .channel_id
            .ok_or(DiscordPolicyError::ChannelNotBound)?;
        let binding = self
            .bindings
            .get(&(context.application_id, guild_id, channel_id))
            .ok_or(DiscordPolicyError::UnknownChannelBinding)?;
        if !binding.allowed_members.contains(&context.member_id) {
            return Err(DiscordPolicyError::MemberNotAllowed);
        }
        Ok(DiscordDispatchAuthorization {
            organization_id: binding.target.organization_id,
            room_id: binding.target.room_id,
            agent_id: binding.target.agent_id,
            discord_member_id: context.member_id,
            admission: DiscordTaskAdmission::ApprovalRequired,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DiscordPolicyError {
    #[error("invalid Discord snowflake")]
    InvalidSnowflake,
    #[error("Discord task policy is disabled")]
    Disabled,
    #[error("Discord direct messages are unsupported")]
    DirectMessagesUnsupported,
    #[error("Discord channel is not bound")]
    ChannelNotBound,
    #[error("Discord application, guild, and channel are not bound")]
    UnknownChannelBinding,
    #[error("Discord member is not allowlisted")]
    MemberNotAllowed,
    #[error("Discord guild maps to more than one organization")]
    GuildOrganizationConflict,
    #[error("duplicate Discord application/guild/channel binding")]
    DuplicateChannelBinding,
    #[error("Discord channel binding limit exceeded")]
    TooManyChannelBindings,
    #[error("duplicate Discord member in allowlist")]
    DuplicateMember,
    #[error("Discord member allowlist limit exceeded")]
    TooManyMembers,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> DiscordSnowflake {
        DiscordSnowflake::parse(value).unwrap()
    }

    fn binding(
        application: &str,
        guild: &str,
        channel: &str,
        organization: u128,
        allowed: &[&str],
    ) -> DiscordChannelBinding {
        DiscordChannelBinding::new(
            id(application),
            id(guild),
            id(channel),
            DiscordTaskTarget::new(
                Uuid::from_u128(organization),
                Uuid::from_u128(2),
                Uuid::from_u128(3),
            ),
            allowed.iter().map(|member| id(member)),
        )
        .unwrap()
    }

    fn context(
        application: &str,
        guild: Option<&str>,
        channel: Option<&str>,
        member: &str,
    ) -> DiscordCommandContext {
        DiscordCommandContext {
            application_id: id(application),
            guild_id: guild.map(id),
            channel_id: channel.map(id),
            member_id: id(member),
        }
    }

    #[test]
    fn snowflakes_require_canonical_nonzero_bounded_decimal() {
        assert_eq!(id("175928847299117063").to_string(), "175928847299117063");
        assert_eq!(id("18446744073709551615").get(), u64::MAX);
        for invalid in [
            "",
            "0",
            "00",
            "01",
            "+1",
            "-1",
            "18446744073709551616",
            "123456789012345678901",
            "１２３",
        ] {
            assert!(DiscordSnowflake::parse(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn default_policy_denies_even_a_valid_guild_member() {
        assert_eq!(
            DiscordTaskPolicy::default().authorize(context("10", Some("20"), Some("40"), "30")),
            Err(DiscordPolicyError::Disabled)
        );
    }

    #[test]
    fn configured_binding_authorizes_only_exact_app_guild_channel_and_member() {
        let policy =
            DiscordTaskPolicy::configured([binding("10", "20", "40", 1, &["30"])]).unwrap();
        let result = policy
            .authorize(context("10", Some("20"), Some("40"), "30"))
            .unwrap();
        assert_eq!(result.organization_id(), Uuid::from_u128(1));
        assert_eq!(result.room_id(), Uuid::from_u128(2));
        assert_eq!(result.agent_id(), Uuid::from_u128(3));
        assert_eq!(result.discord_member_id(), id("30"));
        assert_eq!(result.admission(), DiscordTaskAdmission::ApprovalRequired);
    }

    #[test]
    fn direct_messages_wrong_app_guild_and_channel_fail_closed() {
        let policy =
            DiscordTaskPolicy::configured([binding("10", "20", "40", 1, &["30"])]).unwrap();
        assert_eq!(
            policy.authorize(context("10", None, None, "30")),
            Err(DiscordPolicyError::DirectMessagesUnsupported)
        );
        assert_eq!(
            policy.authorize(context("10", Some("20"), None, "30")),
            Err(DiscordPolicyError::ChannelNotBound)
        );
        assert_eq!(
            policy.authorize(context("11", Some("20"), Some("40"), "30")),
            Err(DiscordPolicyError::UnknownChannelBinding)
        );
        assert_eq!(
            policy.authorize(context("10", Some("21"), Some("40"), "30")),
            Err(DiscordPolicyError::UnknownChannelBinding)
        );
        assert_eq!(
            policy.authorize(context("10", Some("20"), Some("41"), "30")),
            Err(DiscordPolicyError::UnknownChannelBinding)
        );
    }

    #[test]
    fn non_allowlisted_member_is_denied_without_role_or_identity_mapping() {
        let policy =
            DiscordTaskPolicy::configured([binding("10", "20", "40", 1, &["30"])]).unwrap();
        assert_eq!(
            policy.authorize(context("10", Some("20"), Some("40"), "31")),
            Err(DiscordPolicyError::MemberNotAllowed)
        );
    }

    #[test]
    fn duplicate_channel_binding_member_and_guild_org_conflict_are_rejected() {
        assert_eq!(
            DiscordTaskPolicy::configured([
                binding("10", "20", "40", 1, &["30"]),
                binding("10", "20", "40", 1, &["31"]),
            ])
            .unwrap_err(),
            DiscordPolicyError::DuplicateChannelBinding
        );
        assert_eq!(
            DiscordTaskPolicy::configured([
                binding("10", "20", "40", 1, &["30"]),
                binding("10", "20", "41", 2, &["31"]),
            ])
            .unwrap_err(),
            DiscordPolicyError::GuildOrganizationConflict
        );
        assert_eq!(
            DiscordChannelBinding::new(
                id("10"),
                id("20"),
                id("40"),
                DiscordTaskTarget::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3),),
                [id("30"), id("30")],
            )
            .unwrap_err(),
            DiscordPolicyError::DuplicateMember
        );
    }

    #[test]
    fn channel_and_allowlist_cardinality_are_bounded() {
        let too_many_bindings =
            (1..=65).map(|channel| binding("10", "20", &channel.to_string(), 1, &[]));
        assert_eq!(
            DiscordTaskPolicy::configured(too_many_bindings).unwrap_err(),
            DiscordPolicyError::TooManyChannelBindings
        );

        let too_many_members =
            (1..=129).map(|member| DiscordSnowflake::parse(&member.to_string()).unwrap());
        assert_eq!(
            DiscordChannelBinding::new(
                id("10"),
                id("20"),
                id("40"),
                DiscordTaskTarget::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3),),
                too_many_members,
            )
            .unwrap_err(),
            DiscordPolicyError::TooManyMembers
        );
    }
}
