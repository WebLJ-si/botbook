//! Agent-per-account and per-person restrictions, enforced where work is claimed.
use super::{OrgStore, audit, now, profiles, storage, uuid, validate_actor};
use crate::profiles::ProfilePaths;
use botbook_core::access::{
    AccessOverview, AccountBlock, AccountRule, AccountRuleStatus, UserRule, UserRuleStatus,
};
use botbook_core::routing::{AgentRouteConfig, LinkMode};
use botbook_core::{DriverKind, Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

const WEEK_SECONDS: i64 = 7 * 24 * 60 * 60;
/// A percent reading older than this no longer proves that an account is below its limit.
pub const PERCENT_FRESH_SECONDS: i64 = 30 * 60;
const MAX_RULES: usize = 256;

fn tokens_used(
    tx: &Transaction<'_>,
    condition: &str,
    id: &str,
    other: &str,
    now: i64,
) -> Result<u64> {
    // `condition` is one of the two constant clauses below, never caller-supplied SQL.
    let sql = format!(
        "SELECT COALESCE(SUM(a.input_tokens+a.output_tokens),0) FROM execution_attempts a JOIN tasks t ON t.id=a.task_id WHERE a.measurement='provider_reported' AND a.started_at>=?3 AND {condition}"
    );
    let value: i64 = tx
        .query_row(
            &sql,
            params![id, other, now.saturating_sub(WEEK_SECONDS)],
            |r| r.get(0),
        )
        .map_err(storage)?;
    u64::try_from(value).map_err(storage)
}

/// An agent's use includes that of the agents it created.
fn agent_account_tokens(tx: &Transaction<'_>, agent: &str, profile: &str, now: i64) -> Result<u64> {
    tokens_used(
        tx,
        "a.agent_id IN (WITH RECURSIVE family(id) AS (VALUES(?1) UNION SELECT c.child_agent_id FROM family JOIN lead_delegation_children c ON c.lead_agent_id=family.id) SELECT id FROM family) AND a.profile_id=?2",
        agent,
        profile,
        now,
    )
}

/// Tokens of the tasks a person created, and of room work their messages led to, whoever's
/// account ran it.
fn user_tokens(tx: &Transaction<'_>, user: &str, now: i64) -> Result<u64> {
    tokens_used(
        tx,
        "(t.created_by=?1 OR t.id IN (WITH RECURSIVE said(id) AS (SELECT id FROM collaboration_messages WHERE author_kind='human' AND user_id=?1 UNION SELECT m.id FROM said JOIN collaboration_dispatch d ON said.id IN (d.message_id,d.root_message_id) JOIN collaboration_messages m ON m.task_id=d.task_id), led(id) AS (SELECT d.task_id FROM said JOIN collaboration_dispatch d ON said.id IN (d.message_id,d.root_message_id)) SELECT id FROM led UNION SELECT b.task_id FROM led JOIN agent_bus_requests b ON b.sender_task_id=led.id)) AND ?2=''",
        user,
        "",
        now,
    )
}

/// The people whose room messages led to these two, followed back through the tasks of agent
/// authors to what those tasks were given.
pub(super) fn requesters(tx: &Transaction<'_>, message: Uuid, root: Uuid) -> Result<Vec<String>> {
    let mut statement = tx
        .prepare("WITH RECURSIVE source(id) AS (VALUES(?1),(?2) UNION SELECT m.id FROM source JOIN collaboration_messages a ON a.id=source.id JOIN collaboration_dispatch d ON d.task_id=a.task_id JOIN collaboration_messages m ON m.id IN (d.message_id,d.root_message_id)) SELECT DISTINCT m.user_id FROM source JOIN collaboration_messages m ON m.id=source.id WHERE m.author_kind='human'")
        .map_err(storage)?;
    statement
        .query_map(params![message.to_string(), root.to_string()], |r| r.get(0))
        .map_err(storage)?
        .collect::<std::result::Result<Vec<String>, _>>()
        .map_err(storage)
}

/// The creator of a task and everyone who asked for it. The rules of each of them apply.
fn people(tx: &Transaction<'_>, task: Uuid) -> Result<Vec<String>> {
    let creator: String = tx
        .query_row(
            "SELECT created_by FROM tasks WHERE id=?1",
            [task.to_string()],
            |r| r.get(0),
        )
        .map_err(storage)?;
    let source: Option<(String, String)> = tx
        .query_row(
            "SELECT message_id,root_message_id FROM collaboration_dispatch WHERE task_id=?1 OR task_id=(SELECT sender_task_id FROM agent_bus_requests WHERE task_id=?1)",
            [task.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let mut people = match source {
        Some((message, root)) => requesters(tx, uuid(message)?, uuid(root)?)?,
        None => Vec::new(),
    };
    if !people.contains(&creator) {
        people.push(creator);
    }
    Ok(people)
}

/// Whether a person's weekly token limit is used up.
fn out_of_tokens(tx: &Transaction<'_>, user: &str, now: i64) -> Result<bool> {
    Ok(match restriction(tx, user)? {
        Some((_, Some(limit))) => user_tokens(tx, user, now)? >= limit,
        _ => false,
    })
}

/// Whether everyone behind a room message may have this agent work for them.
pub(super) fn may_dispatch(
    tx: &Transaction<'_>,
    people: &[String],
    agent: Uuid,
    primary: Uuid,
    route: &AgentRouteConfig,
) -> Result<bool> {
    let clock = now()?;
    for user in people {
        match require_agent(tx, uuid(user.clone())?, agent) {
            Ok(()) => {}
            Err(Error::Forbidden) => return Ok(false),
            Err(error) => return Err(error),
        }
        if out_of_tokens(tx, user, clock)? {
            return Ok(false);
        }
    }
    let accounts: Vec<Uuid> = if route.links.is_empty() {
        vec![primary]
    } else {
        route
            .links
            .iter()
            .filter(|link| link.mode != LinkMode::Never)
            .map(|link| link.profile_id)
            .collect()
    };
    for profile in accounts {
        let mut granted = true;
        for user in people {
            granted &=
                user_account_block(tx, user, profile, clock)? != Some(AccountBlock::NotAllowed);
        }
        if granted {
            return Ok(true);
        }
    }
    Ok(false)
}

fn account_status(
    tx: &Transaction<'_>,
    agent: Uuid,
    rule: AccountRule,
    now: i64,
) -> Result<AccountRuleStatus> {
    let profile = rule.profile_id.to_string();
    let used_tokens = agent_account_tokens(tx, &agent.to_string(), &profile, now)?;
    let observed: Option<(u8, i64)> = tx
        .query_row(
            "SELECT used_percent,observed_at FROM account_usage_observations WHERE profile_id=?1",
            [&profile],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let fresh = observed.filter(|(_, at)| now.saturating_sub(*at) <= PERCENT_FRESH_SECONDS);
    let blocked = if !rule.allowed {
        Some(AccountBlock::NotAllowed)
    } else if rule.weekly_tokens.is_some_and(|limit| used_tokens >= limit) {
        Some(AccountBlock::TokenLimit)
    } else {
        match (rule.max_account_percent, fresh) {
            (Some(_), None) => Some(AccountBlock::PercentUnknown),
            (Some(limit), Some((percent, _))) if percent >= limit => {
                Some(AccountBlock::AccountPercent)
            }
            _ => None,
        }
    };
    Ok(AccountRuleStatus {
        agent_id: agent,
        profile_id: rule.profile_id,
        allowed: rule.allowed,
        weekly_tokens: rule.weekly_tokens,
        max_account_percent: rule.max_account_percent,
        used_tokens,
        account_percent: observed.map(|(percent, _)| percent),
        percent_observed_at: observed.map(|(_, at)| at),
        blocked,
    })
}

/// Agent, profile, allowed, weekly tokens, account percent.
type RuleRow = (String, String, bool, Option<i64>, Option<u8>);

fn rule_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RuleRow> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
}

/// The rules of the agent and of every lead above it, so creating a child is no way around them.
fn account_block(
    tx: &Transaction<'_>,
    agent: Uuid,
    profile: Uuid,
    now: i64,
) -> Result<Option<AccountBlock>> {
    let mut statement = tx
        .prepare("WITH RECURSIVE line(id) AS (VALUES(?1) UNION SELECT c.lead_agent_id FROM line JOIN lead_delegation_children c ON c.child_agent_id=line.id) SELECT id FROM line")
        .map_err(storage)?;
    let line = statement
        .query_map([agent.to_string()], |r| r.get::<_, String>(0))
        .map_err(storage)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(storage)?;
    let mut found = None;
    for member in line {
        found = worst(found, own_account_block(tx, uuid(member)?, profile, now)?);
    }
    Ok(found)
}

/// "Never" outranks "not now".
fn worst(first: Option<AccountBlock>, second: Option<AccountBlock>) -> Option<AccountBlock> {
    if second == Some(AccountBlock::NotAllowed) {
        second
    } else {
        first.or(second)
    }
}

fn own_account_block(
    tx: &Transaction<'_>,
    agent: Uuid,
    profile: Uuid,
    now: i64,
) -> Result<Option<AccountBlock>> {
    let row = tx
        .query_row(
            "SELECT agent_id,profile_id,allowed,weekly_tokens,max_account_percent FROM agent_account_rules WHERE agent_id=?1 AND profile_id=?2",
            params![agent.to_string(), profile.to_string()],
            rule_row,
        )
        .optional()
        .map_err(storage)?;
    let Some((_, _, allowed, tokens, percent)) = row else {
        return Ok(None);
    };
    let rule = AccountRule {
        profile_id: profile,
        allowed,
        weekly_tokens: tokens.map(u64::try_from).transpose().map_err(storage)?,
        max_account_percent: percent,
    };
    Ok(account_status(tx, agent, rule, now)?.blocked)
}

/// The restriction which applies to `user`; owners and administrators have none.
fn restriction(tx: &Transaction<'_>, user: &str) -> Result<Option<(bool, Option<u64>)>> {
    let row: Option<(bool, Option<i64>)> = tx
        .query_row(
            "SELECT r.all_agents,r.weekly_tokens FROM user_access_rules r JOIN users u ON u.id=r.user_id WHERE r.user_id=?1 AND u.role NOT IN ('owner','admin')",
            [user],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    row.map(|(all, tokens)| Ok((all, tokens.map(u64::try_from).transpose().map_err(storage)?)))
        .transpose()
}

/// Fails when a restricted person may not use this agent.
pub(super) fn require_agent(tx: &Transaction<'_>, user: Uuid, agent: Uuid) -> Result<()> {
    if let Some((false, _)) = restriction(tx, &user.to_string())? {
        let granted: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM user_agent_access WHERE user_id=?1 AND agent_id=?2)",
                params![user.to_string(), agent.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !granted {
            return Err(Error::Forbidden);
        }
    }
    Ok(())
}

/// Why a restricted person may not use this account now: a profile they were not given, or an
/// account the provider reports as used up to their share.
/// Only these providers report how full an account is; elsewhere a percent limit says nothing.
fn reports_percent(kind: &str) -> bool {
    matches!(kind, "claude_cli" | "codex_cli")
}

fn user_account_block(
    tx: &Transaction<'_>,
    user: &str,
    profile: Uuid,
    now: i64,
) -> Result<Option<AccountBlock>> {
    let row: Option<(bool, Option<u8>)> = tx
        .query_row(
            "SELECT r.all_profiles,r.max_account_percent FROM user_access_rules r JOIN users u ON u.id=r.user_id WHERE r.user_id=?1 AND u.role NOT IN ('owner','admin')",
            [user],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((all_profiles, percent)) = row else {
        return Ok(None);
    };
    let profile = profile.to_string();
    if !all_profiles {
        let granted: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM user_profile_access WHERE user_id=?1 AND profile_id=?2)",
                params![user, profile],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !granted {
            return Ok(Some(AccountBlock::NotAllowed));
        }
    }
    let Some(limit) = percent else {
        return Ok(None);
    };
    let kind: Option<String> = tx
        .query_row("SELECT kind FROM profiles WHERE id=?1", [&profile], |r| {
            r.get(0)
        })
        .optional()
        .map_err(storage)?;
    if !kind.is_some_and(|kind| reports_percent(&kind)) {
        return Ok(None);
    }
    let observed: Option<(u8, i64)> = tx
        .query_row(
            "SELECT used_percent,observed_at FROM account_usage_observations WHERE profile_id=?1",
            [&profile],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    Ok(
        match observed.filter(|(_, at)| now.saturating_sub(*at) <= PERCENT_FRESH_SECONDS) {
            None => Some(AccountBlock::PercentUnknown),
            Some((used, _)) if used >= limit => Some(AccountBlock::AccountPercent),
            Some(_) => None,
        },
    )
}

/// Why this task may not use this account now: what the work was authorized for, the
/// restrictions of its people and the agent's rules. The claim gate and every route choice ask here.
fn link_block(
    tx: &Transaction<'_>,
    task: Uuid,
    people: &[String],
    agent: Uuid,
    profile: Uuid,
    now: i64,
) -> Result<Option<AccountBlock>> {
    if !super::collaboration::backup_authorized(tx, task, profile)? {
        return Ok(Some(AccountBlock::NotAllowed));
    }
    let mut found = None;
    for user in people {
        found = worst(found, user_account_block(tx, user, profile, now)?);
    }
    Ok(worst(found, account_block(tx, agent, profile, now)?))
}

/// Whether a task may use this account now.
pub(super) fn may_use(tx: &Transaction<'_>, task: Uuid, profile: Uuid) -> Result<bool> {
    let agent: String = tx
        .query_row(
            "SELECT agent_id FROM tasks WHERE id=?1",
            [task.to_string()],
            |r| r.get(0),
        )
        .map_err(storage)?;
    Ok(link_block(tx, task, &people(tx, task)?, uuid(agent)?, profile, now()?)?.is_none())
}

/// The route as account selection may see it: accounts this task cannot use now read `Never`.
pub(super) fn usable_route(
    tx: &Transaction<'_>,
    task: Uuid,
    route: &AgentRouteConfig,
) -> Result<AgentRouteConfig> {
    let mut usable = route.clone();
    for link in &mut usable.links {
        if link.mode != LinkMode::Never && !may_use(tx, task, link.profile_id)? {
            link.mode = LinkMode::Never;
        }
    }
    Ok(usable)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Gate {
    /// Run on the current link.
    Run,
    /// Move to this later link first; `true` when it needs a person's approval.
    Switch(usize, bool),
    /// A limit is reached everywhere; try again later.
    Wait,
    /// The task may never run under the current rules.
    Forbidden,
}

/// Decides, inside the claim transaction, whether a queued task may start and on which link.
pub(super) fn gate(
    tx: &Transaction<'_>,
    task: Uuid,
    agent: Uuid,
    primary: Uuid,
    route: &AgentRouteConfig,
) -> Result<Gate> {
    let current: i64 = tx
        .query_row(
            "SELECT route_index FROM tasks WHERE id=?1",
            [task.to_string()],
            |r| r.get(0),
        )
        .map_err(storage)?;
    let current = usize::try_from(current).map_err(storage)?;
    let clock = now()?;
    let people = people(tx, task)?;
    for user in &people {
        match require_agent(tx, uuid(user.clone())?, agent) {
            Ok(()) => {}
            Err(Error::Forbidden) => return Ok(Gate::Forbidden),
            Err(error) => return Err(error),
        }
    }
    for user in &people {
        if out_of_tokens(tx, user, clock)? {
            return Ok(Gate::Wait);
        }
    }
    if route.links.is_empty() {
        return Ok(
            match link_block(tx, task, &people, agent, primary, clock)? {
                None => Gate::Run,
                Some(AccountBlock::NotAllowed) => Gate::Forbidden,
                Some(_) => Gate::Wait,
            },
        );
    }
    let mut limited = false;
    for (index, link) in route.links.iter().enumerate().skip(current) {
        if link.mode == LinkMode::Never {
            continue;
        }
        match link_block(tx, task, &people, agent, link.profile_id, clock)? {
            None if index == current => return Ok(Gate::Run),
            None => return Ok(Gate::Switch(index, link.mode == LinkMode::Ask)),
            Some(AccountBlock::NotAllowed) => {}
            Some(_) => limited = true,
        }
    }
    Ok(if limited { Gate::Wait } else { Gate::Forbidden })
}

fn valid_limit(value: Option<u64>) -> bool {
    value.is_none_or(|v| v > 0 && v <= i64::MAX as u64)
}

impl OrgStore {
    /// Every configured rule with the usage it is measured against.
    pub fn access_overview(&self, actor: &Principal) -> Result<AccessOverview> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let clock = now()?;
        let mut accounts = Vec::new();
        let mut statement = tx
            .prepare("SELECT agent_id,profile_id,allowed,weekly_tokens,max_account_percent FROM agent_account_rules ORDER BY agent_id,profile_id")
            .map_err(storage)?;
        let rows = statement
            .query_map([], rule_row)
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        for (agent, profile, allowed, tokens, percent) in rows {
            let rule = AccountRule {
                profile_id: uuid(profile)?,
                allowed,
                weekly_tokens: tokens.map(u64::try_from).transpose().map_err(storage)?,
                max_account_percent: percent,
            };
            accounts.push(account_status(&tx, uuid(agent)?, rule, clock)?);
        }
        let mut users = Vec::new();
        let mut statement = tx
            .prepare("SELECT u.id,u.name,u.role,COALESCE(r.all_agents,1),r.weekly_tokens,COALESCE(r.all_profiles,1),r.max_account_percent FROM users u LEFT JOIN user_access_rules r ON r.user_id=u.id ORDER BY u.name LIMIT 200")
            .map_err(storage)?;
        let rows = statement
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, bool>(5)?,
                    r.get::<_, Option<u8>>(6)?,
                ))
            })
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        for (id, username, role, all_agents, tokens, all_profiles, max_percent) in rows {
            let mut granted_profiles = tx
                .prepare(
                    "SELECT profile_id FROM user_profile_access WHERE user_id=?1 ORDER BY profile_id",
                )
                .map_err(storage)?;
            let profile_ids = granted_profiles
                .query_map([&id], |r| r.get::<_, String>(0))
                .map_err(storage)?
                .map(|value| uuid(value.map_err(storage)?))
                .collect::<Result<Vec<_>>>()?;
            let mut granted = tx
                .prepare(
                    "SELECT agent_id FROM user_agent_access WHERE user_id=?1 ORDER BY agent_id",
                )
                .map_err(storage)?;
            let agent_ids = granted
                .query_map([&id], |r| r.get::<_, String>(0))
                .map_err(storage)?
                .map(|value| uuid(value.map_err(storage)?))
                .collect::<Result<Vec<_>>>()?;
            users.push(UserRuleStatus {
                used_tokens: user_tokens(&tx, &id, clock)?,
                user_id: uuid(id)?,
                username,
                role: serde_json::from_value(serde_json::Value::String(role)).map_err(storage)?,
                all_agents,
                agent_ids,
                weekly_tokens: tokens.map(u64::try_from).transpose().map_err(storage)?,
                all_profiles,
                profile_ids,
                max_account_percent: max_percent,
            });
        }
        Ok(AccessOverview { accounts, users })
    }

    /// Replaces the account rules of one agent.
    pub fn set_agent_account_rules(
        &mut self,
        actor: &Principal,
        agent: Uuid,
        rules: &[AccountRule],
    ) -> Result<()> {
        actor.write()?;
        actor.admin()?;
        let mut seen = std::collections::HashSet::new();
        if rules.len() > MAX_RULES
            || rules.iter().any(|rule| {
                !seen.insert(rule.profile_id)
                    || !valid_limit(rule.weekly_tokens)
                    || rule
                        .max_account_percent
                        .is_some_and(|p| !(1..=100).contains(&p))
            })
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        profiles::resolve_agent(&tx, Some(agent))?;
        tx.execute(
            "DELETE FROM agent_account_rules WHERE agent_id=?1",
            [agent.to_string()],
        )
        .map_err(storage)?;
        for rule in rules {
            if rule.allowed && rule.weekly_tokens.is_none() && rule.max_account_percent.is_none() {
                continue;
            }
            let kind: String = tx
                .query_row(
                    "SELECT kind FROM profiles WHERE id=?1",
                    [rule.profile_id.to_string()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(storage)?
                .ok_or(Error::NotFound)?;
            // A limit on an account which reports nothing could never be met.
            if rule.max_account_percent.is_some() && !reports_percent(&kind) {
                return Err(Error::InvalidInput);
            }
            tx.execute(
                "INSERT INTO agent_account_rules(agent_id,profile_id,allowed,weekly_tokens,max_account_percent) VALUES(?1,?2,?3,?4,?5)",
                params![
                    agent.to_string(),
                    rule.profile_id.to_string(),
                    rule.allowed,
                    rule.weekly_tokens.map(|v| v as i64),
                    rule.max_account_percent
                ],
            )
            .map_err(storage)?;
        }
        // A changed rule may free work which is waiting for a limit.
        tx.execute(
            "UPDATE tasks SET not_before=0 WHERE state='queued' AND agent_id=?1",
            [agent.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "access.agent_accounts_updated",
            &agent.to_string(),
        )?;
        tx.commit().map_err(storage)
    }

    /// Replaces the restriction of one person who is not an owner or administrator.
    pub fn set_user_rule(&mut self, actor: &Principal, user: Uuid, rule: &UserRule) -> Result<()> {
        actor.write()?;
        actor.admin()?;
        if rule.agent_ids.len() > MAX_RULES
            || rule.profile_ids.len() > MAX_RULES
            || !valid_limit(rule.weekly_tokens)
            || rule
                .max_account_percent
                .is_some_and(|p| !(1..=100).contains(&p))
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let role: String = tx
            .query_row(
                "SELECT role FROM users WHERE id=?1",
                [user.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if matches!(role.as_str(), "owner" | "admin") {
            return Err(Error::InvalidInput);
        }
        for table in [
            "user_agent_access",
            "user_profile_access",
            "user_access_rules",
        ] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE user_id=?1"),
                [user.to_string()],
            )
            .map_err(storage)?;
        }
        if !rule.all_agents
            || rule.weekly_tokens.is_some()
            || !rule.all_profiles
            || rule.max_account_percent.is_some()
        {
            tx.execute(
                "INSERT INTO user_access_rules(user_id,all_agents,weekly_tokens,all_profiles,max_account_percent) VALUES(?1,?2,?3,?4,?5)",
                params![
                    user.to_string(),
                    rule.all_agents,
                    rule.weekly_tokens.map(|v| v as i64),
                    rule.all_profiles,
                    rule.max_account_percent
                ],
            )
            .map_err(storage)?;
            if !rule.all_profiles {
                for profile in &rule.profile_ids {
                    let known: bool = tx
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id=?1)",
                            [profile.to_string()],
                            |r| r.get(0),
                        )
                        .map_err(storage)?;
                    if !known {
                        return Err(Error::NotFound);
                    }
                    tx.execute(
                        "INSERT OR IGNORE INTO user_profile_access(user_id,profile_id) VALUES(?1,?2)",
                        params![user.to_string(), profile.to_string()],
                    )
                    .map_err(storage)?;
                }
            }
            if !rule.all_agents {
                for agent in &rule.agent_ids {
                    profiles::resolve_agent(&tx, Some(*agent))?;
                    tx.execute(
                        "INSERT OR IGNORE INTO user_agent_access(user_id,agent_id) VALUES(?1,?2)",
                        params![user.to_string(), agent.to_string()],
                    )
                    .map_err(storage)?;
                }
            }
        }
        tx.execute(
            "UPDATE tasks SET not_before=0 WHERE state='queued' AND created_by=?1",
            [user.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "access.user_updated",
            &user.to_string(),
        )?;
        tx.commit().map_err(storage)
    }

    /// Stores the highest percent a provider reported for one account.
    pub fn record_account_percent(&mut self, profile: Uuid, used_percent: u8) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO account_usage_observations(profile_id,used_percent,observed_at) VALUES(?1,?2,?3) ON CONFLICT(profile_id) DO UPDATE SET used_percent=excluded.used_percent,observed_at=excluded.observed_at",
                params![profile.to_string(), used_percent.min(100), now()?],
            )
            .map_err(storage)?;
        Ok(())
    }

    /// Accounts whose percent the daemon must keep reading because a rule depends on it, with
    /// the profile directories its CLI needs. A Claude account without consent is left out.
    pub fn accounts_with_percent_rules(&self) -> Result<Vec<(Uuid, DriverKind, ProfilePaths)>> {
        let mut statement = self
            .conn
            // Agent rules name their account; a person's limit covers every account they may use.
            .prepare("SELECT profile_id FROM agent_account_rules WHERE max_account_percent IS NOT NULL AND allowed=1 UNION SELECT p.id FROM profiles p JOIN user_access_rules r ON r.max_account_percent IS NOT NULL JOIN users u ON u.id=r.user_id WHERE u.role NOT IN ('owner','admin') AND p.kind IN ('claude_cli','codex_cli') AND (r.all_profiles=1 OR EXISTS(SELECT 1 FROM user_profile_access a WHERE a.user_id=r.user_id AND a.profile_id=p.id))")
            .map_err(storage)?;
        let ids = statement
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?
            .map(|value| uuid(value.map_err(storage)?))
            .collect::<Result<Vec<_>>>()?;
        let mut accounts = Vec::new();
        for id in ids {
            let profile = self.profile_for_worker(id)?;
            if profile.kind == DriverKind::ClaudeCli && !profile.subscription_opt_in {
                continue;
            }
            accounts.push((id, profile.kind, self.materialize_profile_paths(id)?));
        }
        Ok(accounts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::routing::{BotPolicy, ChainLink};
    use botbook_core::{EnqueueRequest, Execution, Role, Scope, Secret};

    fn rule(profile_id: Uuid) -> AccountRule {
        AccountRule {
            profile_id,
            allowed: true,
            weekly_tokens: None,
            max_account_percent: None,
        }
    }

    fn ask(org: &mut OrgStore, actor: &Principal, agent: Uuid, key: &str) -> Result<Uuid> {
        Ok(org
            .enqueue_request(
                actor,
                &EnqueueRequest {
                    input: "work",
                    shared: false,
                    approval: false,
                    key,
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: None,
                    channel_id: None,
                },
            )?
            .id)
    }

    fn blocked(org: &OrgStore, actor: &Principal, agent: Uuid) -> Option<AccountBlock> {
        let overview = org.access_overview(actor).unwrap();
        overview
            .accounts
            .iter()
            .find(|a| a.agent_id == agent)
            .unwrap()
            .blocked
    }

    fn spend(org: &OrgStore, task: Uuid, input: i64, output: i64) {
        org.conn
            .execute(
                "UPDATE execution_attempts SET measurement='provider_reported',input_tokens=?1,cached_input_tokens=0,output_tokens=?2 WHERE task_id=?3",
                params![input, output, task.to_string()],
            )
            .unwrap();
    }

    #[test]
    fn an_agent_created_by_a_lead_shares_the_leads_limits() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let first = org.agents(&owner).unwrap()[0].clone();
        let child = org
            .create_agent(&owner, "child", first.profile_id)
            .unwrap()
            .id;
        let one = ask(&mut org, &owner, child, "one").unwrap();
        org.claim().unwrap().unwrap();
        spend(&org, one, 70, 30);
        org.complete(one, "done").unwrap();
        org.conn
            .execute(
                "INSERT INTO lead_delegation_children(lead_agent_id,child_agent_id,created_by_task_id,created_at) VALUES(?1,?2,?3,1)",
                params![first.id.to_string(), child.to_string(), one.to_string()],
            )
            .unwrap();
        let capped = AccountRule {
            weekly_tokens: Some(100),
            ..rule(first.profile_id)
        };
        org.set_agent_account_rules(&owner, first.id, &[capped])
            .unwrap();
        // The child's use counts for the lead, and the lead's limit holds for both.
        assert_eq!(
            blocked(&org, &owner, first.id),
            Some(AccountBlock::TokenLimit)
        );
        for (agent, key) in [(child, "two"), (first.id, "three")] {
            ask(&mut org, &owner, agent, key).unwrap();
            assert!(org.claim().unwrap().is_none());
        }
    }

    #[test]
    fn a_persons_percent_limit_reads_the_accounts_which_report_one() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let member = org
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let ana = org.authenticate(&member).unwrap();
        let lead = org.agents(&owner).unwrap()[0].id;
        let codex = org
            .create_profile(&owner, "codex", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        org.set_user_rule(
            &owner,
            ana.user_id,
            &UserRule {
                all_agents: true,
                agent_ids: Vec::new(),
                weekly_tokens: None,
                all_profiles: true,
                profile_ids: Vec::new(),
                max_account_percent: Some(50),
            },
        )
        .unwrap();
        let polled: Vec<_> = org
            .accounts_with_percent_rules()
            .unwrap()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        assert_eq!(polled, vec![codex]);
        // The mock account of the lead reports no percent, so it cannot hold her work back.
        let task = ask(&mut org, &ana, lead, "work").unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, task);
    }

    #[test]
    fn account_selection_ranks_only_accounts_the_task_may_use() {
        use botbook_core::routing::RouteSelection;
        for limited in [false, true] {
            let (_dir, store, org_id, token) = crate::tests::fixture();
            let mut org = store.open(org_id).unwrap();
            let owner = org.authenticate(&token).unwrap();
            let [primary, backup] = ["primary", "backup"].map(|name| {
                org.create_profile(&owner, name, DriverKind::CodexCli, false)
                    .unwrap()
                    .id
            });
            let agent = org.create_agent(&owner, "coder", primary).unwrap().id;
            // One run on the primary account makes the backup the least used one.
            let seed = ask(&mut org, &owner, agent, "seed").unwrap();
            org.claim().unwrap().unwrap();
            org.complete(seed, "done").unwrap();
            let links = [primary, backup]
                .map(|profile| ChainLink::new(profile, LinkMode::Auto))
                .to_vec();
            org.set_agent_route_selection(
                &owner,
                agent,
                links,
                BotPolicy::default(),
                RouteSelection::LeastUsed,
                0,
            )
            .unwrap();
            if limited {
                org.record_account_percent(backup, 90).unwrap();
            }
            let held = AccountRule {
                allowed: limited,
                max_account_percent: limited.then_some(50),
                ..rule(backup)
            };
            org.set_agent_account_rules(&owner, agent, &[held]).unwrap();
            let task = ask(&mut org, &owner, agent, "work").unwrap();
            assert_eq!(org.claim().unwrap().unwrap().id, task);
            assert_eq!(org.profile_for_task(task).unwrap().id, primary);
        }
    }

    #[test]
    fn a_token_limit_moves_work_to_the_backup_account_and_then_waits() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let first = org.agents(&owner).unwrap()[0].clone();
        let (agent, primary) = (first.id, first.profile_id);
        let backup = org
            .create_profile(&owner, "backup", DriverKind::Mock, false)
            .unwrap()
            .id;
        let links = [primary, backup]
            .map(|profile| ChainLink::new(profile, LinkMode::Auto))
            .to_vec();
        org.set_agent_route(&owner, agent, links, BotPolicy::default(), 0)
            .unwrap();
        let capped = AccountRule {
            weekly_tokens: Some(100),
            ..rule(primary)
        };
        org.set_agent_account_rules(&owner, agent, &[capped])
            .unwrap();

        let one = ask(&mut org, &owner, agent, "one").unwrap();
        org.claim().unwrap().unwrap();
        assert_eq!(org.profile_for_task(one).unwrap().id, primary);
        spend(&org, one, 70, 30);
        org.complete(one, "done").unwrap();

        let two = ask(&mut org, &owner, agent, "two").unwrap();
        assert!(org.claim().unwrap().is_none(), "first pass only switches");
        org.claim().unwrap().unwrap();
        assert_eq!(org.profile_for_task(two).unwrap().id, backup);
        spend(&org, two, 60, 0);
        org.complete(two, "done").unwrap();

        let both = [
            capped,
            AccountRule {
                weekly_tokens: Some(60),
                ..rule(backup)
            },
        ];
        org.set_agent_account_rules(&owner, agent, &both).unwrap();
        let three = ask(&mut org, &owner, agent, "three").unwrap();
        assert!(org.claim().unwrap().is_none());
        assert_eq!(org.task(&owner, three).unwrap().state, "queued");
        let overview = org.access_overview(&owner).unwrap();
        assert_eq!(overview.accounts.len(), 2);
        assert!(
            overview
                .accounts
                .iter()
                .all(|a| a.blocked == Some(AccountBlock::TokenLimit))
        );
        // Raising the limit wakes the waiting task at once.
        org.set_agent_account_rules(&owner, agent, &[]).unwrap();
        org.claim().unwrap().unwrap();
        assert!(org.verify_audit().unwrap() > 0);
    }

    #[test]
    fn forbidden_accounts_fail_and_percent_limits_need_a_reading() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let first = org.agents(&owner).unwrap()[0].clone();
        let (agent, primary) = (first.id, first.profile_id);

        let codex = org
            .create_profile(&owner, "codex", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        assert!(matches!(
            org.set_agent_account_rules(
                &owner,
                agent,
                &[AccountRule {
                    max_account_percent: Some(70),
                    ..rule(primary)
                }]
            ),
            Err(Error::InvalidInput)
        ));
        let denied = AccountRule {
            allowed: false,
            ..rule(primary)
        };
        org.set_agent_account_rules(&owner, agent, &[denied])
            .unwrap();
        let task = ask(&mut org, &owner, agent, "denied").unwrap();
        assert!(org.claim().unwrap().is_none());
        let failed = org.task(&owner, task).unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(failed.error.as_deref(), Some("access_not_allowed"));

        let agent = org.create_agent(&owner, "coder", codex).unwrap().id;
        let percent = AccountRule {
            max_account_percent: Some(70),
            ..rule(codex)
        };
        org.set_agent_account_rules(&owner, agent, &[percent])
            .unwrap();
        ask(&mut org, &owner, agent, "percent").unwrap();
        assert!(org.claim().unwrap().is_none(), "no reading, no proof");
        assert_eq!(
            blocked(&org, &owner, agent),
            Some(AccountBlock::PercentUnknown)
        );
        org.record_account_percent(codex, 70).unwrap();
        assert_eq!(
            blocked(&org, &owner, agent),
            Some(AccountBlock::AccountPercent)
        );
        org.record_account_percent(codex, 69).unwrap();
        org.set_agent_account_rules(&owner, agent, &[percent])
            .unwrap();
        org.claim().unwrap().unwrap();
        assert_eq!(org.accounts_with_percent_rules().unwrap().len(), 1);

        for bad in [0, 101] {
            let broken = AccountRule {
                max_account_percent: Some(bad),
                ..rule(codex)
            };
            assert!(matches!(
                org.set_agent_account_rules(&owner, agent, &[broken]),
                Err(Error::InvalidInput)
            ));
        }
    }

    #[test]
    fn a_restricted_member_uses_only_granted_agents_within_a_weekly_limit() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let first = org.agents(&owner).unwrap()[0].clone();
        let (agent, profile) = (first.id, first.profile_id);
        let other = org.create_agent(&owner, "other", profile).unwrap().id;
        let secret = org
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let ana = org.authenticate(&secret).unwrap();
        let only_other = UserRule {
            all_agents: false,
            agent_ids: vec![other],
            weekly_tokens: Some(50),
            all_profiles: true,
            profile_ids: vec![],
            max_account_percent: None,
        };
        assert!(matches!(
            org.set_user_rule(&ana, ana.user_id, &only_other),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            org.set_user_rule(&owner, owner.user_id, &only_other),
            Err(Error::InvalidInput)
        ));
        let before = ask(&mut org, &ana, agent, "queued-before").unwrap();
        org.set_user_rule(&owner, ana.user_id, &only_other).unwrap();
        assert!(matches!(
            ask(&mut org, &ana, agent, "blocked"),
            Err(Error::Forbidden)
        ));
        // Work queued before the restriction is refused when it would start.
        assert!(org.claim().unwrap().is_none());
        assert_eq!(org.task(&owner, before).unwrap().state, "failed");
        // The owner is never restricted.
        let mine = ask(&mut org, &owner, agent, "owner").unwrap();
        org.claim().unwrap().unwrap();
        org.complete(mine, "done").unwrap();

        let spent = ask(&mut org, &ana, other, "first").unwrap();
        org.claim().unwrap().unwrap();
        spend(&org, spent, 40, 10);
        org.complete(spent, "done").unwrap();
        let next = ask(&mut org, &ana, other, "second").unwrap();
        assert!(org.claim().unwrap().is_none());
        assert_eq!(org.task(&owner, next).unwrap().state, "queued");
        let status = org
            .access_overview(&owner)
            .unwrap()
            .users
            .into_iter()
            .find(|u| u.user_id == ana.user_id)
            .unwrap();
        assert_eq!((status.used_tokens, status.all_agents), (50, false));
    }

    #[test]
    fn a_person_uses_only_granted_accounts_and_waits_at_their_share() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let agent = org.agents(&owner).unwrap()[0].id;
        let secret = org
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let ana = org.authenticate(&secret).unwrap();
        let mut rule = UserRule {
            all_agents: true,
            agent_ids: vec![],
            weekly_tokens: None,
            all_profiles: false,
            profile_ids: vec![],
            max_account_percent: None,
        };
        org.set_user_rule(&owner, ana.user_id, &rule).unwrap();
        let refused = ask(&mut org, &ana, agent, "no account").unwrap();
        assert!(org.claim().unwrap().is_none());
        assert_eq!(org.task(&owner, refused).unwrap().state, "failed");
        // The owner is never limited to accounts.
        let mine = ask(&mut org, &owner, agent, "owner").unwrap();
        org.claim().unwrap().unwrap();
        org.complete(mine, "done").unwrap();

        // A percent limit means something only on an account which reports one: her own Codex.
        let (profile, agent) = (Uuid::new_v4(), Uuid::new_v4());
        org.conn
            .execute(
                "INSERT INTO profiles(id,kind,subscription_opt_in,name,owner_user_id) VALUES(?1,'codex_cli',0,'ana-codex',?2)",
                params![profile.to_string(), ana.user_id.to_string()],
            )
            .unwrap();
        org.conn
            .execute(
                "INSERT INTO agents(id,profile_id,name) VALUES(?1,?2,'ana-coder')",
                params![agent.to_string(), profile.to_string()],
            )
            .unwrap();
        rule.profile_ids = vec![profile];
        rule.max_account_percent = Some(50);
        org.set_user_rule(&owner, ana.user_id, &rule).unwrap();
        let waiting = ask(&mut org, &ana, agent, "no reading").unwrap();
        assert!(org.claim().unwrap().is_none());
        assert_eq!(org.task(&owner, waiting).unwrap().state, "queued");
        org.record_account_percent(profile, 80).unwrap();
        assert!(org.claim().unwrap().is_none());
        org.record_account_percent(profile, 20).unwrap();
        org.set_user_rule(&owner, ana.user_id, &rule).unwrap();
        assert!(org.claim().unwrap().is_some());
        let status = org
            .access_overview(&owner)
            .unwrap()
            .users
            .into_iter()
            .find(|u| u.user_id == ana.user_id)
            .unwrap();
        assert_eq!(
            (
                status.all_profiles,
                status.profile_ids,
                status.max_account_percent
            ),
            (false, vec![profile], Some(50))
        );
    }
}

#[cfg(test)]
mod origin_tests {
    use botbook_core::{EnqueueRequest, Execution};

    #[test]
    fn only_the_person_route_marks_a_task_as_written_by_a_person() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let request = |key| EnqueueRequest {
            input: "work",
            shared: false,
            approval: false,
            key,
            execution: &Execution::Mock,
            agent_id: None,
            session_id: None,
            channel_id: None,
        };
        let machine = org.enqueue_request(&owner, &request("machine")).unwrap();
        let person = org
            .enqueue_from_person(&owner, &request("person"), false)
            .unwrap();
        assert!(!org.task_from_person(machine.id).unwrap());
        assert!(org.task_from_person(person.id).unwrap());
    }
}
