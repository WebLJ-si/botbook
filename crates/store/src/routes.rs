//! Durable per-agent routing preferences and enqueue-time route snapshots.
use super::{OrgStore, audit, storage, validate_actor};
use botbook_core::routing::{
    AgentRouteConfig, BotPolicy, ChainLink, LinkMode, MAX_AGENT_ROUTE_LINKS, RouteSelection,
    UsageFilter,
};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub(super) fn snapshot_for_agent(tx: &Transaction<'_>, agent: Uuid) -> Result<AgentRouteConfig> {
    let row: Option<(String, String, String, i64)> = tx
        .query_row(
            "SELECT links_json,policy_json,selection,revision FROM agent_routes WHERE agent_id=?1",
            [agent.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(storage)?;
    match row {
        None => default_route_config(tx, agent),
        Some((links, policy, selection, revision)) => Ok(AgentRouteConfig {
            links: serde_json::from_str(&links).map_err(storage)?,
            policy: serde_json::from_str(&policy).map_err(storage)?,
            selection: serde_json::from_str(&format!("\"{selection}\"")).map_err(storage)?,
            revision,
        }),
    }
}

fn default_route_config(tx: &Transaction<'_>, agent: Uuid) -> Result<AgentRouteConfig> {
    let selection: String = tx
        .query_row(
            "SELECT default_route_selection FROM agents WHERE id=?1",
            [agent.to_string()],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    let selection =
        serde_json::from_value(serde_json::Value::String(selection)).map_err(storage)?;
    Ok(AgentRouteConfig {
        selection,
        ..AgentRouteConfig::default()
    })
}

pub(super) fn current_candidate(
    tx: &Transaction<'_>,
    task: Uuid,
) -> Result<(Uuid, i64, AgentRouteConfig)> {
    let (primary, snapshot, index, state): (String, String, i64, String) = tx
        .query_row(
            "SELECT profile_id,route_snapshot,route_index,state FROM tasks WHERE id=?1",
            [task.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    if state != "running" {
        return Err(Error::Conflict);
    }
    let config: AgentRouteConfig = serde_json::from_str(&snapshot).map_err(storage)?;
    let candidate = if config.links.is_empty() {
        if index != 0 {
            return Err(Error::Conflict);
        }
        Uuid::parse_str(&primary).map_err(storage)?
    } else {
        let link = config.links.get(index as usize).ok_or(Error::NotFound)?;
        if link.mode == LinkMode::Never {
            return Err(Error::Conflict);
        }
        link.profile_id
    };
    // Access is rechecked by `profile_for_task` immediately before driver construction.
    Ok((candidate, index, config))
}

/// The first usable link after the active one.
fn next_link(config: &AgentRouteConfig, current: i64) -> Option<usize> {
    config
        .links
        .iter()
        .enumerate()
        .skip(usize::try_from(current).ok()?.checked_add(1)?)
        .find(|(_, link)| link.mode != LinkMode::Never)
        .map(|(position, _)| position)
}

/// Ends the running attempt as failed and queues the task for the link at `next_index`.
fn fail_over(
    tx: &Transaction<'_>,
    task: Uuid,
    config: &AgentRouteConfig,
    next_index: usize,
    action: &str,
    reason: &str,
) -> Result<()> {
    let next_state = if config.links[next_index].mode == LinkMode::Ask {
        "awaiting_approval"
    } else {
        "queued"
    };
    let changed = tx
        .execute(
            "UPDATE tasks SET state=?1,route_index=?2,not_before=0 WHERE id=?3 AND state='running'",
            params![next_state, next_index as i64, task.to_string()],
        )
        .map_err(storage)?;
    if changed != 1 {
        return Err(Error::Conflict);
    }
    super::usage::finish(tx, task, "failed")?;
    audit(tx, "daemon", action, &task.to_string())?;
    super::event(
        tx,
        task,
        if next_state == "awaiting_approval" {
            "awaiting_approval"
        } else {
            "waiting"
        },
        reason,
    )
}

/// Returns the frozen route link with the fewest provider-attempt records in the preceding
/// seven days. The original link order breaks ties; `never` links are never candidates.
pub(super) fn least_used_route_index(
    tx: &Transaction<'_>,
    config: &AgentRouteConfig,
) -> Result<Option<usize>> {
    let upper = super::now()?;
    let cutoff = upper.saturating_sub(7 * 24 * 60 * 60);
    let mut best: Option<(usize, i64)> = None;
    for (index, link) in config.links.iter().enumerate() {
        if link.mode == LinkMode::Never {
            continue;
        }
        let count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE profile_id=?1 AND started_at>=?2 AND started_at<=?3 AND driver_kind NOT IN ('mock','mechanical')",
                params![link.profile_id.to_string(), cutoff, upper],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if best.is_none_or(|(_, best_count)| count < best_count) {
            best = Some((index, count));
        }
    }
    Ok(best.map(|(index, _)| index))
}

pub(super) enum CostAwareChoice {
    Ranked(usize),
    Manual(usize, &'static str),
}

/// Rank frozen eligible links from explicit profile prices and this agent's observed mix.
/// The latest 1000 complete provider-reported observations bound work in the rolling window.
pub(super) fn cost_aware_route_index(
    tx: &Transaction<'_>,
    agent: Uuid,
    config: &AgentRouteConfig,
) -> Result<CostAwareChoice> {
    let candidates = config
        .links
        .iter()
        .enumerate()
        .filter(|(_, link)| link.mode != LinkMode::Never)
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(CostAwareChoice::Manual(0, "no_eligible_links"));
    }
    let manual_index = candidates[0].0;
    let upper = super::now()?;
    let cutoff = upper.saturating_sub(7 * 24 * 60 * 60);
    let mut statement = tx
        .prepare(
            "SELECT input_tokens,cached_input_tokens,output_tokens FROM execution_attempts \
             WHERE agent_id=?1 AND started_at>=?2 AND started_at<=?3 \
             AND measurement='provider_reported' AND input_tokens IS NOT NULL \
             AND cached_input_tokens IS NOT NULL AND output_tokens IS NOT NULL \
             ORDER BY started_at DESC,id DESC LIMIT 1000",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map(params![agent.to_string(), cutoff, upper], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(storage)?;
    let mut mix = [0_u128; 3];
    let mut observations = 0_u64;
    for row in rows {
        let (input, cached, output) = row.map_err(storage)?;
        if input < 0 || cached < 0 || output < 0 || cached > input {
            continue;
        }
        let Some(next_input) = mix[0].checked_add((input - cached) as u128) else {
            return Ok(CostAwareChoice::Manual(manual_index, "mix_overflow"));
        };
        let Some(next_cached) = mix[1].checked_add(cached as u128) else {
            return Ok(CostAwareChoice::Manual(manual_index, "mix_overflow"));
        };
        let Some(next_output) = mix[2].checked_add(output as u128) else {
            return Ok(CostAwareChoice::Manual(manual_index, "mix_overflow"));
        };
        mix = [next_input, next_cached, next_output];
        observations = observations.saturating_add(1);
    }
    if observations == 0 {
        return Ok(CostAwareChoice::Manual(manual_index, "no_measured_mix"));
    }
    let mut best: Option<(usize, u128)> = None;
    for (index, link) in candidates {
        let rates: Option<(i64, i64, i64)> = tx
            .query_row(
                "SELECT input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million FROM profile_token_prices WHERE profile_id=?1",
                [link.profile_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((input_rate, cached_rate, output_rate)) = rates else {
            return Ok(CostAwareChoice::Manual(
                manual_index,
                "missing_explicit_rates",
            ));
        };
        let (Ok(input_rate), Ok(cached_rate), Ok(output_rate)) = (
            u128::try_from(input_rate),
            u128::try_from(cached_rate),
            u128::try_from(output_rate),
        ) else {
            return Ok(CostAwareChoice::Manual(
                manual_index,
                "invalid_explicit_rates",
            ));
        };
        let Some(score) = mix[0]
            .checked_mul(input_rate)
            .and_then(|value| {
                mix[1]
                    .checked_mul(cached_rate)
                    .and_then(|cached| value.checked_add(cached))
            })
            .and_then(|value| {
                mix[2]
                    .checked_mul(output_rate)
                    .and_then(|output| value.checked_add(output))
            })
        else {
            return Ok(CostAwareChoice::Manual(manual_index, "cost_overflow"));
        };
        if best.is_none_or(|(_, best_score)| score < best_score) {
            best = Some((index, score));
        }
    }
    Ok(best
        .map(|(index, _)| CostAwareChoice::Ranked(index))
        .unwrap_or(CostAwareChoice::Manual(manual_index, "no_eligible_links")))
}

pub(super) enum LeastBusyChoice {
    Ready(usize),
    Busy,
    NoCandidate,
}

/// Choose an idle candidate with the fewest active execution attempts. If every eligible
/// candidate is active, leave the task queued for a later recheck. Route order breaks ties.
pub(super) fn least_busy_route_index(
    tx: &Transaction<'_>,
    config: &AgentRouteConfig,
    primary: Uuid,
) -> Result<LeastBusyChoice> {
    let mut candidates = config
        .links
        .iter()
        .enumerate()
        .filter(|(_, link)| link.mode != LinkMode::Never)
        .map(|(index, link)| (index, link.profile_id))
        .collect::<Vec<_>>();
    if candidates.is_empty() && config.links.is_empty() {
        candidates.push((0, primary));
    }
    let mut least: Option<(usize, i64)> = None;
    for (index, profile) in candidates {
        let active: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE profile_id=?1 AND state='running'",
                [profile.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if least.is_none_or(|(_, count)| active < count) {
            least = Some((index, active));
        }
    }
    match least {
        None => Ok(LeastBusyChoice::NoCandidate),
        Some((_, active)) if active > 0 => Ok(LeastBusyChoice::Busy),
        Some((index, _)) => Ok(LeastBusyChoice::Ready(index)),
    }
}

impl OrgStore {
    /// Returns the immutable route snapshot and active link index for a running task.
    pub fn route_for_running_task(&self, task: Uuid) -> Result<(AgentRouteConfig, usize)> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        let (_, index, config) = current_candidate(&tx, task)?;
        let index = usize::try_from(index).map_err(storage)?;
        Ok((config, index))
    }

    #[cfg(test)]
    pub(crate) fn route_snapshot_for_task(&self, task: Uuid) -> Result<AgentRouteConfig> {
        let value: String = self
            .conn
            .query_row(
                "SELECT route_snapshot FROM tasks WHERE id=?1",
                [task.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        serde_json::from_str(&value).map_err(storage)
    }

    pub fn advance_route_after_quota(&mut self, task: Uuid) -> Result<bool> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (_, index, config) = current_candidate(&tx, task)?;
        let next_index = next_link(&config, index);
        let next = next_index.is_some();
        if let Some(next_index) = next_index {
            fail_over(
                &tx,
                task,
                &config,
                next_index,
                "task.quota_fallback",
                "quota_exhausted",
            )?;
        } else {
            super::bus::fail_request(&tx, task)?;
            tx.execute("UPDATE tasks SET state='failed',error_key='quota_exhausted' WHERE id=?1 AND state='running'", [task.to_string()]).map_err(storage)?;
            super::usage::finish(&tx, task, "failed")?;
            audit(&tx, "daemon", "task.quota_exhausted", &task.to_string())?;
            super::event(&tx, task, "failed", "quota_exhausted")?;
        }
        tx.commit().map_err(storage)?;
        Ok(next)
    }

    /// Moves a task whose profile could not be reached to the next backup. Without a backup the
    /// task is left untouched, so the caller records the original failure.
    pub fn advance_route_to_backup(&mut self, task: Uuid) -> Result<bool> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (_, index, config) = current_candidate(&tx, task)?;
        let Some(next_index) = next_link(&config, index) else {
            return Ok(false);
        };
        fail_over(
            &tx,
            task,
            &config,
            next_index,
            "task.backup_fallback",
            "profile_unreachable",
        )?;
        tx.commit().map_err(storage)?;
        Ok(true)
    }

    /// Move a running task to a later route link selected by the daemon policy.
    /// The target must be in the frozen snapshot and cannot be a `never` link.
    pub fn advance_route_to(&mut self, task: Uuid, next_index: usize) -> Result<()> {
        let next_index = i64::try_from(next_index).map_err(|_| Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (_, current_index, config) = current_candidate(&tx, task)?;
        if next_index <= current_index {
            return Err(Error::InvalidInput);
        }
        let target = config
            .links
            .get(usize::try_from(next_index).map_err(storage)?)
            .ok_or(Error::InvalidInput)?;
        if target.mode == LinkMode::Never {
            return Err(Error::InvalidInput);
        }
        let next_state = if target.mode == LinkMode::Ask {
            "awaiting_approval"
        } else {
            "queued"
        };
        let changed = tx
            .execute(
                "UPDATE tasks SET state=?1,route_index=?2,not_before=0 WHERE id=?3 AND state='running'",
                params![next_state, next_index, task.to_string()],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(Error::Conflict);
        }
        super::usage::finish(&tx, task, "deferred")?;
        audit(&tx, "daemon", "task.route_selected", &task.to_string())?;
        super::event(
            &tx,
            task,
            if next_state == "awaiting_approval" {
                "awaiting_approval"
            } else {
                "waiting"
            },
            "policy_route",
        )?;
        tx.commit().map_err(storage)
    }

    pub fn agent_route(&self, actor: &Principal, agent: Uuid) -> Result<AgentRouteConfig> {
        actor.read(false)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                [agent.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let row: Option<(String, String, String, i64)> = tx
            .query_row(
            "SELECT links_json,policy_json,selection,revision FROM agent_routes WHERE agent_id=?1",
                [agent.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(storage)?;
        match row {
            None => default_route_config(&tx, agent),
            Some((links, policy, selection, revision)) => Ok(AgentRouteConfig {
                links: serde_json::from_str(&links).map_err(storage)?,
                policy: serde_json::from_str(&policy).map_err(storage)?,
                selection: serde_json::from_str(&format!("\"{selection}\"")).map_err(storage)?,
                revision,
            }),
        }
    }

    pub fn set_agent_route(
        &mut self,
        actor: &Principal,
        agent: Uuid,
        links: Vec<ChainLink>,
        policy: BotPolicy,
        expected_revision: i64,
    ) -> Result<AgentRouteConfig> {
        self.set_agent_route_selection(
            actor,
            agent,
            links,
            policy,
            RouteSelection::Fixed,
            expected_revision,
        )
    }

    pub fn set_agent_route_selection(
        &mut self,
        actor: &Principal,
        agent: Uuid,
        links: Vec<ChainLink>,
        policy: BotPolicy,
        selection: RouteSelection,
        expected_revision: i64,
    ) -> Result<AgentRouteConfig> {
        actor.write()?;
        actor.admin()?;
        if links.len() > MAX_AGENT_ROUTE_LINKS
            || !(0..i64::MAX).contains(&expected_revision)
            || (!links.is_empty() && links.iter().all(|link| link.mode == LinkMode::Never))
            || links.iter().any(|link| {
                link.profile_id.is_nil()
                    || link.hours.is_some_and(|h| h.start > 23 || h.end > 23)
                    || matches!(link.usage, Some(UsageFilter::AtMost(v) | UsageFilter::AtLeast(v)) if v > 100)
            })
        {
            return Err(Error::InvalidInput);
        }
        let mut seen = std::collections::HashSet::new();
        if links.iter().any(|link| !seen.insert(link.profile_id)) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                [agent.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let primary: String = tx
            .query_row(
                "SELECT profile_id FROM agents WHERE id=?1",
                [agent.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if links
            .first()
            .is_some_and(|first| first.profile_id.to_string() != primary)
        {
            return Err(Error::InvalidInput);
        }
        for link in &links {
            super::profiles::authorize_profile_use(&tx, actor.user_id, link.profile_id)?;
        }
        let current: i64 = tx
            .query_row(
                "SELECT COALESCE((SELECT revision FROM agent_routes WHERE agent_id=?1),0)",
                [agent.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if current != expected_revision {
            return Err(Error::Conflict);
        }
        let revision = current + 1;
        let links_json = serde_json::to_string(&links).map_err(storage)?;
        let policy_json = serde_json::to_string(&policy).map_err(storage)?;
        let selection_json = serde_json::to_string(&selection).map_err(storage)?;
        let selection_key = selection_json.trim_matches('"');
        tx.execute("INSERT INTO agent_routes(agent_id,links_json,policy_json,selection,revision,updated_by) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(agent_id) DO UPDATE SET links_json=excluded.links_json,policy_json=excluded.policy_json,selection=excluded.selection,revision=excluded.revision,updated_by=excluded.updated_by", params![agent.to_string(), links_json, policy_json, selection_key, revision, actor.user_id.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent.route_updated",
            &agent.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(AgentRouteConfig {
            links,
            policy,
            selection,
            revision,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::routing::LinkMode;
    use botbook_core::usage::{TokenPriceRates, TokenUsage};
    use botbook_core::{DriverKind, EnqueueRequest, Execution};

    #[test]
    fn only_new_agents_default_to_cost_aware_and_frozen_routes_survive_overrides() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let existing = org.agents(&actor).unwrap()[0].id;
        org.conn
            .execute(
                "UPDATE agents SET default_route_selection='fixed' WHERE id=?1",
                [existing.to_string()],
            )
            .unwrap();
        assert_eq!(
            org.agent_route(&actor, existing).unwrap().selection,
            RouteSelection::Fixed
        );

        let primary = org
            .create_profile(&actor, "cost-default-primary", DriverKind::Mock, false)
            .unwrap()
            .id;
        let new_agent = org
            .create_agent(&actor, "cost-default-new", primary)
            .unwrap()
            .id;
        assert_eq!(
            org.agent_route(&actor, new_agent).unwrap().selection,
            RouteSelection::CostAware
        );
        let first = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "snapshot cost-aware default",
                    shared: false,
                    approval: false,
                    key: "cost-default-before-override",
                    execution: &Execution::Mock,
                    agent_id: Some(new_agent),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(
            org.route_snapshot_for_task(first.id).unwrap().selection,
            RouteSelection::CostAware
        );

        org.set_agent_route_selection(
            &actor,
            new_agent,
            Vec::new(),
            BotPolicy::default(),
            RouteSelection::Fixed,
            0,
        )
        .unwrap();
        assert_eq!(
            org.agent_route(&actor, new_agent).unwrap().selection,
            RouteSelection::Fixed
        );
        let second = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "snapshot fixed override",
                    shared: false,
                    approval: false,
                    key: "cost-default-after-override",
                    execution: &Execution::Mock,
                    agent_id: Some(new_agent),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(
            org.route_snapshot_for_task(second.id).unwrap().selection,
            RouteSelection::Fixed
        );
        assert_eq!(
            org.route_snapshot_for_task(first.id).unwrap().selection,
            RouteSelection::CostAware
        );
    }

    #[test]
    fn an_unreachable_profile_hands_the_task_down_the_backup_queue() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let backups = ["second", "third"].map(|name| {
            org.create_profile(&actor, name, DriverKind::Mock, false)
                .unwrap()
                .id
        });
        let links = [primary, backups[0], backups[1]]
            .map(|profile| ChainLink::new(profile, LinkMode::Auto))
            .to_vec();
        org.set_agent_route(&actor, agent, links, BotPolicy::default(), 0)
            .unwrap();
        let session = org
            .create_session(&actor, Some(agent), "Backups", false)
            .unwrap();
        let task = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "answer from whoever is up",
                    shared: false,
                    approval: false,
                    key: "backup-queue",
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        for expected in [primary, backups[0]] {
            org.claim().unwrap().unwrap();
            assert_eq!(org.profile_for_task(task.id).unwrap().id, expected);
            assert!(org.advance_route_to_backup(task.id).unwrap());
        }
        org.claim().unwrap().unwrap();
        assert_eq!(org.profile_for_task(task.id).unwrap().id, backups[1]);
        assert!(!org.advance_route_to_backup(task.id).unwrap());
        // The last link keeps running so its own error can be recorded.
        assert_eq!(org.task(&actor, task.id).unwrap().state, "running");
        assert_eq!(org.messages(&actor, session.id, None).unwrap().len(), 1);
        assert!(org.verify_audit().unwrap() > 0);
    }

    #[test]
    fn route_config_is_revision_checked_and_frozen_at_enqueue() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let secondary = org
            .create_profile(&actor, "fallback", DriverKind::Mock, false)
            .unwrap()
            .id;
        let links = vec![
            ChainLink::new(primary, LinkMode::Auto),
            ChainLink::new(secondary, LinkMode::Auto),
        ];
        let config = org
            .set_agent_route(&actor, agent, links.clone(), BotPolicy::default(), 0)
            .unwrap();
        assert_eq!(config.revision, 1);
        assert!(matches!(
            org.set_agent_route(&actor, agent, links.clone(), BotPolicy::default(), 0),
            Err(Error::Conflict)
        ));

        let session = org
            .create_session(&actor, Some(agent), "Fallback continuity", false)
            .unwrap();
        let task = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "preserve this conversation",
                    shared: false,
                    approval: false,
                    key: "route-snapshot",
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(org.route_snapshot_for_task(task.id).unwrap().links, links);
        assert_eq!(org.claim().unwrap().unwrap().profile_id, primary);
        let first_context = org.context_for_worker(task.id).unwrap();
        assert!(org.advance_route_after_quota(task.id).unwrap());
        assert_eq!(org.messages(&actor, session.id, None).unwrap().len(), 1);
        org.set_agent_route(
            &actor,
            agent,
            vec![ChainLink::new(primary, LinkMode::Auto)],
            BotPolicy::default(),
            1,
        )
        .unwrap();
        assert_eq!(org.route_snapshot_for_task(task.id).unwrap().links.len(), 2);
        drop(org);

        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let resumed = org.claim().unwrap().unwrap();
        assert_eq!(resumed.id, task.id);
        assert_eq!(resumed.session_id, Some(session.id));
        assert_eq!(org.profile_for_task(task.id).unwrap().id, secondary);
        assert_eq!(
            serde_json::to_value(org.context_for_worker(task.id).unwrap()).unwrap(),
            serde_json::to_value(first_context).unwrap()
        );
        assert_eq!(org.messages(&actor, session.id, None).unwrap().len(), 1);
        org.complete(task.id, "fallback answer").unwrap();
        let primary_attempt = org.profile_usage(&actor, primary, None).unwrap();
        let secondary_attempt = org.profile_usage(&actor, secondary, None).unwrap();
        assert_eq!(primary_attempt.attempts[0].state, "failed");
        assert_eq!(secondary_attempt.attempts[0].state, "completed");
        assert_eq!(org.messages(&actor, session.id, None).unwrap().len(), 2);
        let terminal = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "no fallback remains",
                    shared: false,
                    approval: false,
                    key: "quota-terminal",
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        assert!(!org.advance_route_after_quota(terminal.id).unwrap());
        let failed = org.task(&actor, terminal.id).unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(failed.error.as_deref(), Some("quota_exhausted"));
        assert!(org.verify_audit().unwrap() >= 4);
    }

    #[test]
    fn configured_route_wake_replays_one_opened_event_after_restart_without_attempt() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let task = org
            .enqueue(&actor, "wait for route window", false, false, "window-wake")
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, task.id);

        let wake_at = crate::now().unwrap().saturating_add(3600);
        let attempts_before: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE task_id=?1",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        org.defer_route_until_window_open(task.id, wake_at).unwrap();
        let persisted_wake_at: i64 = org
            .conn
            .query_row(
                "SELECT not_before FROM tasks WHERE id=?1",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(persisted_wake_at, wake_at);
        let attempts: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE task_id=?1",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(attempts, attempts_before, "defer must not add an attempt");
        drop(org);

        let mut reopened = store.open(org_id).unwrap();
        let reopened_wake_at: i64 = reopened
            .conn
            .query_row(
                "SELECT not_before FROM tasks WHERE id=?1",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(reopened_wake_at, wake_at);
        assert!(reopened.claim().unwrap().is_none());
        reopened
            .conn
            .execute(
                "UPDATE tasks SET not_before=0 WHERE id=?1",
                [task.id.to_string()],
            )
            .unwrap();
        assert_eq!(reopened.claim().unwrap().unwrap().id, task.id);
        let events = reopened
            .conn
            .prepare("SELECT kind,data FROM events WHERE task_id=?1 ORDER BY id")
            .unwrap()
            .query_map([task.id.to_string()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        let opened = events
            .iter()
            .position(|event| event.0 == "route_window_opened")
            .unwrap();
        let running = events
            .iter()
            .enumerate()
            .skip(opened + 1)
            .find(|(_, event)| event.0 == "running")
            .map(|(index, _)| index)
            .unwrap();
        assert_eq!(events[opened].1, "utc_hour_window");
        assert!(opened < running, "the wake notice must precede running");
        assert_eq!(
            events
                .iter()
                .filter(|event| event.0 == "route_window_opened")
                .count(),
            1
        );
    }

    #[test]
    fn generic_route_retry_does_not_emit_window_opened_event() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let task = org
            .enqueue(&actor, "generic retry", false, false, "generic-retry")
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, task.id);
        org.defer_unavailable_route_until(task.id, crate::now().unwrap() + 3600)
            .unwrap();
        org.conn
            .execute(
                "UPDATE tasks SET not_before=0 WHERE id=?1",
                [task.id.to_string()],
            )
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, task.id);
        let opened: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE task_id=?1 AND kind='route_window_opened'",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(opened, 0);
    }

    #[test]
    fn least_used_selection_is_frozen_counted_and_session_safe() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let plan: String = org
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM execution_attempts WHERE profile_id=?1 AND started_at>=?2 AND started_at<=?3 AND driver_kind NOT IN ('mock','mechanical')",
                params![Uuid::new_v4().to_string(), 1_i64, 2_i64],
                |row| row.get(3),
            )
            .unwrap();
        assert!(
            plan.contains("execution_attempt_profile_started"),
            "rolling provider attempt count should use its bounded range index; plan: {plan}"
        );
        let primary = org
            .create_profile(&actor, "least-primary", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        let secondary = org
            .create_profile(&actor, "least-secondary", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        let agent = org.create_agent(&actor, "least-agent", primary).unwrap();

        // Existing primary work is durable input to the bounded attempt count.
        let seed = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "seed primary attempt",
                    shared: false,
                    approval: false,
                    key: "least-seed",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        org.complete(seed.id, "seed complete").unwrap();

        let config = org
            .set_agent_route_selection(
                &actor,
                agent.id,
                vec![
                    ChainLink::new(primary, LinkMode::Auto),
                    ChainLink::new(secondary, LinkMode::Auto),
                ],
                BotPolicy::default(),
                RouteSelection::LeastUsed,
                0,
            )
            .unwrap();
        assert_eq!(config.selection, RouteSelection::LeastUsed);

        let session = org
            .create_session(&actor, Some(agent.id), "Least-used identity", false)
            .unwrap();
        let first = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "select the less-used profile",
                    shared: false,
                    approval: false,
                    key: "least-first",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(
            org.route_snapshot_for_task(first.id).unwrap().selection,
            RouteSelection::LeastUsed
        );
        let claimed = org.claim().unwrap().unwrap();
        assert_eq!(claimed.id, first.id);
        assert_eq!(claimed.session_id, Some(session.id));
        assert_eq!(org.route_for_running_task(first.id).unwrap().1, 1);
        assert_eq!(org.profile_for_task(first.id).unwrap().id, secondary);
        org.complete(first.id, "secondary selected").unwrap();

        // Equal seven-day counts deterministically return to the first frozen link.
        let second = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "tie breaks by frozen route order",
                    shared: false,
                    approval: false,
                    key: "least-second",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        drop(org);
        let mut org = store.open(org_id).unwrap();
        let resumed = org.claim().unwrap().unwrap();
        assert_eq!(resumed.id, second.id);
        assert_eq!(org.route_for_running_task(second.id).unwrap().1, 0);
        assert_eq!(org.profile_for_task(second.id).unwrap().id, primary);
        org.complete(second.id, "primary selected").unwrap();

        // A `never` link remains excluded even when its provider has the smallest count.
        org.set_agent_route_selection(
            &actor,
            agent.id,
            vec![
                ChainLink::new(primary, LinkMode::Never),
                ChainLink::new(secondary, LinkMode::Auto),
            ],
            BotPolicy::default(),
            RouteSelection::LeastUsed,
            1,
        )
        .unwrap();
        let third = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "never remains unavailable",
                    shared: false,
                    approval: false,
                    key: "least-third",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, third.id);
        assert_eq!(org.route_for_running_task(third.id).unwrap().1, 1);
        assert_eq!(org.profile_for_task(third.id).unwrap().id, secondary);
    }

    #[test]
    fn cost_aware_uses_measured_agent_mix_and_unknowns_keep_manual_order() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let primary = org
            .create_profile(&actor, "cost-primary", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        let secondary = org
            .create_profile(&actor, "cost-secondary", DriverKind::ClaudeCli, false)
            .unwrap()
            .id;
        let agent = org.create_agent(&actor, "cost-agent", primary).unwrap();
        let seed = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "synthetic measured mix",
                    shared: false,
                    approval: false,
                    key: "cost-seed",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        org.record_task_tokens(
            seed.id,
            TokenUsage {
                input: 100,
                cached_input: 80,
                output: 50,
            },
        )
        .unwrap();
        org.complete(seed.id, "measured").unwrap();
        let expensive = TokenPriceRates {
            input_eur_per_million: "10".into(),
            cached_input_eur_per_million: "10".into(),
            output_eur_per_million: "10".into(),
        };
        org.set_profile_token_pricing(&actor, primary, expensive, 0)
            .unwrap();
        org.set_profile_token_pricing(
            &actor,
            secondary,
            TokenPriceRates {
                input_eur_per_million: "1".into(),
                cached_input_eur_per_million: "1".into(),
                output_eur_per_million: "1".into(),
            },
            0,
        )
        .unwrap();
        org.set_agent_route_selection(
            &actor,
            agent.id,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(secondary, LinkMode::Auto),
            ],
            BotPolicy::default(),
            RouteSelection::CostAware,
            0,
        )
        .unwrap();
        let ranked = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "rank from observed mix",
                    shared: false,
                    approval: false,
                    key: "cost-ranked",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        assert_eq!(org.route_for_running_task(ranked.id).unwrap().1, 1);
        org.complete(ranked.id, "selected").unwrap();

        // A missing explicit rate for any eligible link leaves the frozen order intact.
        let unknown = org
            .create_profile(&actor, "cost-unknown", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        org.set_agent_route_selection(
            &actor,
            agent.id,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(unknown, LinkMode::Auto),
                ChainLink::new(secondary, LinkMode::Auto),
            ],
            BotPolicy::default(),
            RouteSelection::CostAware,
            1,
        )
        .unwrap();
        let manual = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "unknown rate uses manual route",
                    shared: false,
                    approval: false,
                    key: "cost-manual",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        assert_eq!(org.route_for_running_task(manual.id).unwrap().1, 0);
        let unranked: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE task_id=?1 AND kind='route_selection_unranked'",
                [manual.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(unranked, 1);
    }

    #[test]
    fn cost_aware_without_measured_mix_keeps_manual_order_and_records_once() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let primary = org
            .create_profile(&actor, "cost-no-mix-primary", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        let cheaper = org
            .create_profile(&actor, "cost-no-mix-cheaper", DriverKind::ClaudeCli, false)
            .unwrap()
            .id;
        let agent = org
            .create_agent(&actor, "cost-no-mix-agent", primary)
            .unwrap();
        for (profile, rate) in [(primary, "10"), (cheaper, "1")] {
            org.set_profile_token_pricing(
                &actor,
                profile,
                TokenPriceRates {
                    input_eur_per_million: rate.into(),
                    cached_input_eur_per_million: rate.into(),
                    output_eur_per_million: rate.into(),
                },
                0,
            )
            .unwrap();
        }
        org.set_agent_route_selection(
            &actor,
            agent.id,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(cheaper, LinkMode::Auto),
            ],
            BotPolicy::default(),
            RouteSelection::CostAware,
            0,
        )
        .unwrap();
        let task = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "no measured mix",
                    shared: false,
                    approval: false,
                    key: "cost-no-mix",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        assert_eq!(org.route_for_running_task(task.id).unwrap().1, 0);
        let unranked: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE task_id=?1 AND kind='route_selection_unranked'",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(unranked, 1);
    }

    #[test]
    fn migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        org.set_agent_route_selection(
            &actor,
            agent,
            Vec::new(),
            BotPolicy::default(),
            RouteSelection::LeastUsed,
            0,
        )
        .unwrap();
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let legacy_agent = org
            .create_agent(&actor, "legacy-default-agent", primary)
            .unwrap()
            .id;
        org.conn
            .execute_batch("DROP TABLE ui_documents; DROP TABLE sandbox_node_bindings; DROP TRIGGER remote_artifact_receipt_immutable_delete; DROP TRIGGER remote_artifact_receipt_immutable_update; DROP TRIGGER remote_artifact_grant_immutable_delete; DROP TRIGGER remote_artifact_grant_immutable_update; DROP TABLE remote_artifact_receipts; DROP INDEX remote_artifact_grants_destination; DROP TABLE remote_artifact_grants; DROP INDEX approved_node_certificates_state; DROP TABLE approved_node_certificates; DROP TRIGGER remote_desktop_control_grant_identity_immutable; DROP TRIGGER remote_desktop_session_task_immutable; DROP INDEX remote_desktop_control_grants_active; DROP TABLE remote_desktop_control_grants; DROP INDEX remote_desktop_sessions_requester; DROP INDEX remote_desktop_sessions_node; DROP INDEX remote_desktop_sessions_task; DROP TABLE remote_desktop_sessions; DROP INDEX remote_desktop_nodes_state; DROP TABLE remote_desktop_nodes; DROP TRIGGER runner_lease_immutable_delete; DROP TRIGGER runner_lease_state_transition; DROP TRIGGER runner_lease_identity_immutable; DROP INDEX runner_lease_ledger_attempt_active; DROP INDEX runner_lease_ledger_task; DROP TABLE runner_lease_ledger; DROP TABLE inbound_webhook_events; DROP TABLE inbound_webhook_tasks; DROP TABLE inbound_webhooks; DROP TABLE task_skill_snapshots; DROP TABLE agent_skills; DROP INDEX execution_attempt_task_sequence; DROP INDEX scheduled_agent_occurrences_hourly; DROP INDEX collaboration_messages_task_created; DROP INDEX execution_attempt_task_state; DROP TABLE scheduled_agent_occurrences; DROP INDEX scheduled_agent_tasks_due; DROP TABLE scheduled_agent_tasks; DROP TRIGGER collaboration_mail_source_no_delete; DROP TRIGGER collaboration_mail_source_identity_immutable; DROP TRIGGER collaboration_mail_source_must_match_message; DROP TABLE collaboration_mail_message_sources; DROP TABLE mailbox_rule_receipt_reservations; DROP INDEX mailbox_rules_source; DROP INDEX mailbox_rules_room; DROP INDEX mailbox_rule_uidvalidity_history_rule; DROP TABLE mailbox_rule_uidvalidity_history; DROP TABLE mailbox_rule_receipts; DROP TABLE mailbox_rules; DROP INDEX lead_delegation_children_active; DROP TABLE lead_delegation_children; DROP TABLE lead_delegation_permissions; DROP INDEX organization_department_members_agent; DROP TABLE organization_department_members; DROP TABLE organization_departments; DROP INDEX task_tool_calls_pending; DROP TABLE task_tool_calls; DROP TABLE agent_bus_suspensions; DROP INDEX agent_result_schema_links_schema; DROP TABLE agent_result_schema_links; DROP TABLE agent_result_schema_assignments; DROP INDEX result_collection_documents_task; DROP INDEX task_result_submissions_schema; DROP TABLE result_collection_documents; DROP TABLE task_result_submissions; DROP TABLE task_result_schemas; DROP TRIGGER artifact_task_transfer_immutable_delete; DROP TRIGGER artifact_task_transfer_immutable_update; DROP INDEX artifact_task_transfers_recipient; DROP TABLE artifact_task_transfers; DROP TRIGGER agent_bus_request_immutable_delete; DROP TRIGGER agent_bus_request_response_immutable; DROP TRIGGER agent_bus_request_identity_immutable; DROP INDEX agent_bus_requests_completed_recent; DROP INDEX agent_bus_requests_pending_deadline; DROP INDEX agent_bus_requests_task_state; DROP TABLE agent_bus_requests; DROP TRIGGER collaboration_message_owner_immutable_update; DROP TRIGGER collaboration_message_owner_immutable_delete; DROP TABLE collaboration_message_owners; DROP TRIGGER execution_attempt_pricing_immutable; DROP TRIGGER execution_attempt_priced_cost_immutable; DROP TABLE profile_token_prices; ALTER TABLE execution_attempts DROP COLUMN cost_eur; ALTER TABLE execution_attempts DROP COLUMN output_eur_micros_per_million; ALTER TABLE execution_attempts DROP COLUMN cached_input_eur_micros_per_million; ALTER TABLE execution_attempts DROP COLUMN input_eur_micros_per_million; ALTER TABLE execution_attempts DROP COLUMN pricing_revision; DROP INDEX execution_attempt_profile_active; DROP INDEX execution_attempt_agent_measured_started; DROP INDEX tasks_created_at_id; ALTER TABLE agents DROP COLUMN default_route_selection; ALTER TABLE tasks DROP COLUMN wake_reason; ALTER TABLE tasks DROP COLUMN is_deferrable; ALTER TABLE tasks DROP COLUMN least_busy_deferrals; ALTER TABLE collaboration_messages DROP COLUMN rich_blocks_json; DROP TABLE user_profile_access; ALTER TABLE user_access_rules DROP COLUMN max_account_percent; ALTER TABLE user_access_rules DROP COLUMN all_profiles; PRAGMA user_version=22; DROP TRIGGER task_chat_question_provenance_immutable_delete; DROP TRIGGER task_chat_question_provenance_immutable_update; DROP INDEX task_chat_question_suspensions_question; DROP TABLE task_chat_question_suspensions; DROP INDEX task_chat_questions_task; DROP TABLE task_chat_questions; DROP TRIGGER collaboration_chat_question_answer_immutable; DROP TRIGGER collaboration_chat_question_definition_immutable; DROP INDEX collaboration_chat_questions_expiry; DROP INDEX collaboration_chat_questions_room_message; DROP TABLE collaboration_chat_questions;")
            .unwrap();
        drop(org);

        let mut migrated = store.open(org_id).unwrap();
        let plan: String = migrated
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM execution_attempts WHERE profile_id=?1 AND started_at>=?2 AND started_at<=?3 AND driver_kind NOT IN ('mock','mechanical')",
                params![Uuid::new_v4().to_string(), 1_i64, 2_i64],
                |row| row.get(3),
            )
            .unwrap();
        assert!(
            plan.contains("execution_attempt_profile_started"),
            "post-migration least-used query should retain its range index: {plan}"
        );
        let active_plan: String = migrated
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM execution_attempts WHERE profile_id=?1 AND state='running'",
                [Uuid::new_v4().to_string()],
                |row| row.get(3),
            )
            .unwrap();
        assert!(
            active_plan.contains("execution_attempt_profile_active"),
            "post-migration least-busy query should use its partial index: {active_plan}"
        );
        let version: i64 = migrated
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, crate::SCHEMA_VERSION);
        let mail_tables: i64 = migrated
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('mailbox_rules','mailbox_rule_receipts','mailbox_rule_uidvalidity_history','mailbox_rule_receipt_reservations','collaboration_mail_message_sources')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(mail_tables, 5);
        let has_bus_recent_index: bool = migrated
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='agent_bus_requests_completed_recent')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(has_bus_recent_index);
        let task_attempt_index: bool = migrated
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='execution_attempt_task_sequence')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(task_attempt_index);
        let has_rule_revision: bool = migrated
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('mailbox_rule_receipts') WHERE name='rule_revision')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(has_rule_revision);
        let rich_blocks_column: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('collaboration_messages') WHERE name='rich_blocks_json'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(rich_blocks_column, 1);
        let question_tables: i64 = migrated
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='collaboration_chat_questions'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(question_tables, 1);
        let task_question_tables: i64 = migrated
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('task_chat_questions','task_chat_question_suspensions')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(task_question_tables, 2);
        let result_assignment_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('agent_result_schema_assignments','agent_result_schema_links')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(result_assignment_tables, 2);
        let delegation_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('lead_delegation_permissions','lead_delegation_children')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(delegation_tables, 2);
        let skill_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('agent_skills','task_skill_snapshots')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(skill_tables, 2);
        let schedule_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('scheduled_agent_tasks','scheduled_agent_occurrences')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(schedule_tables, 2);
        let webhook_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('inbound_webhooks','inbound_webhook_events','inbound_webhook_tasks')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(webhook_tables, 3);
        let webhook_rate_index: bool = migrated.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='inbound_webhook_events_rate')",
            [], |row| row.get(0),
        ).unwrap();
        assert!(webhook_rate_index);
        let schedule_revision_column: bool = migrated.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('scheduled_agent_occurrences') WHERE name='schedule_revision')",
            [], |row| row.get(0),
        ).unwrap();
        assert!(schedule_revision_column);
        let schedule_due_index: bool = migrated.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='scheduled_agent_tasks_due')",
            [], |row| row.get(0),
        ).unwrap();
        assert!(schedule_due_index);
        let schedule_hourly_index: bool = migrated.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='scheduled_agent_occurrences_hourly')",
            [], |row| row.get(0),
        ).unwrap();
        assert!(schedule_hourly_index);
        let node_certificate_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='approved_node_certificates'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(node_certificate_tables, 1);
        let remote_artifact_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('remote_artifact_grants','remote_artifact_receipts')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(remote_artifact_tables, 2);
        let department_tables: i64 = migrated
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('organization_departments','organization_department_members')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(department_tables, 2);
        let remote_desktop_tables: i64 = migrated.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('remote_desktop_nodes','remote_desktop_sessions','remote_desktop_control_grants')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(remote_desktop_tables, 3);
        let result_tables: i64 = migrated
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('task_result_schemas','task_result_submissions','result_collection_documents')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(result_tables, 3);
        let measured_plan: String = migrated
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT input_tokens,cached_input_tokens,output_tokens FROM execution_attempts WHERE agent_id=?1 AND started_at>=?2 AND started_at<=?3 AND measurement='provider_reported' AND input_tokens IS NOT NULL AND cached_input_tokens IS NOT NULL AND output_tokens IS NOT NULL ORDER BY started_at DESC,id DESC LIMIT 1000",
                params![Uuid::new_v4().to_string(), 1_i64, 2_i64],
                |row| row.get(3),
            )
            .unwrap();
        assert!(
            measured_plan.contains("execution_attempt_agent_measured_started"),
            "cost-aware history query should use the bounded partial index; plan: {measured_plan}"
        );
        let date_index: String = migrated
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT id FROM tasks WHERE created_at>=?1 AND created_at<=?2 ORDER BY created_at DESC,id DESC LIMIT ?3",
                params![1_i64, 2_i64, 201_i64],
                |row| row.get(3),
            )
            .unwrap();
        assert!(date_index.contains("tasks_created_at_id"));
        let actor = migrated.authenticate(&token).unwrap();
        assert_eq!(
            migrated.agent_route(&actor, agent).unwrap().selection,
            RouteSelection::LeastUsed,
            "migration should preserve existing route selection"
        );
        assert_eq!(
            migrated
                .agent_route(&actor, legacy_agent)
                .unwrap()
                .selection,
            RouteSelection::Fixed,
            "agents existing before migration keep the historical fixed default"
        );
        assert_eq!(
            migrated
                .set_agent_route_selection(
                    &actor,
                    agent,
                    Vec::new(),
                    BotPolicy::default(),
                    RouteSelection::LeastBusy,
                    1,
                )
                .unwrap()
                .selection,
            RouteSelection::LeastBusy
        );
        drop(migrated);
        let restarted = store.open(org_id).unwrap();
        let version: i64 = restarted
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, crate::SCHEMA_VERSION);
        let task_question_tables: i64 = restarted.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('task_chat_questions','task_chat_question_suspensions')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(task_question_tables, 2);
    }

    #[test]
    fn least_busy_defers_until_an_idle_link_and_wakes_fairly_after_reopen() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let secondary = org
            .create_profile(&actor, "least-busy-secondary", DriverKind::Mock, false)
            .unwrap()
            .id;
        org.set_agent_route_selection(
            &actor,
            agent,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(secondary, LinkMode::Auto),
            ],
            BotPolicy::default(),
            RouteSelection::LeastBusy,
            0,
        )
        .unwrap();

        let enqueue = |org: &mut crate::OrgStore, actor: &Principal, key: &'static str| {
            let session = org.create_session(actor, Some(agent), key, false).unwrap();
            org.enqueue_request(
                actor,
                &EnqueueRequest {
                    input: "preserve this deferred conversation",
                    shared: false,
                    approval: false,
                    key,
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap()
        };
        let first = enqueue(&mut org, &actor, "least-busy-first");
        let second = enqueue(&mut org, &actor, "least-busy-second");
        let deferred = enqueue(&mut org, &actor, "least-busy-deferred");

        assert_eq!(org.claim().unwrap().unwrap().id, first.id);
        assert_eq!(org.route_for_running_task(first.id).unwrap().1, 0);
        assert_eq!(org.claim().unwrap().unwrap().id, second.id);
        assert_eq!(org.route_for_running_task(second.id).unwrap().1, 1);
        let before_deferral = crate::now().unwrap();
        assert!(org.claim().unwrap().is_none());
        let waiting = org.task(&actor, deferred.id).unwrap();
        assert_eq!(waiting.state, "queued");
        let not_before: i64 = org
            .conn
            .query_row(
                "SELECT not_before FROM tasks WHERE id=?1",
                [deferred.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(not_before > before_deferral);
        let persisted_wake_at = crate::now().unwrap().saturating_add(60);
        org.conn
            .execute(
                "UPDATE tasks SET not_before=?1 WHERE id=?2",
                params![persisted_wake_at, deferred.id.to_string()],
            )
            .unwrap();
        let deferrals: i64 = org
            .conn
            .query_row(
                "SELECT least_busy_deferrals FROM tasks WHERE id=?1",
                [deferred.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(deferrals, 1);
        let attempt_count: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE task_id=?1",
                [deferred.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            attempt_count, 0,
            "waiting must not create a phantom attempt"
        );
        drop(org);
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let reopened_wake_at: i64 = org
            .conn
            .query_row(
                "SELECT not_before FROM tasks WHERE id=?1",
                [deferred.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(reopened_wake_at, persisted_wake_at);
        assert!(
            org.claim().unwrap().is_none(),
            "the persisted wake time must survive reopen"
        );
        org.complete(first.id, "first profile is now idle").unwrap();
        org.conn
            .execute(
                "UPDATE tasks SET not_before=0 WHERE id=?1",
                [deferred.id.to_string()],
            )
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, deferred.id);
        assert_eq!(org.route_for_running_task(deferred.id).unwrap().1, 0);
        assert_eq!(org.profile_for_task(deferred.id).unwrap().id, primary);
        assert_eq!(org.task(&actor, deferred.id).unwrap().state, "running");
        assert_eq!(
            org.context_for_worker(deferred.id)
                .unwrap()
                .unwrap()
                .messages[0]
                .content,
            "preserve this deferred conversation"
        );
    }

    #[test]
    fn least_busy_never_bypasses_ask_or_never_links() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let approval = org
            .create_profile(&actor, "least-busy-ask", DriverKind::Mock, false)
            .unwrap()
            .id;
        let never = org
            .create_profile(&actor, "least-busy-never", DriverKind::Mock, false)
            .unwrap()
            .id;
        org.set_agent_route_selection(
            &actor,
            agent,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(approval, LinkMode::Ask),
                ChainLink::new(never, LinkMode::Never),
            ],
            BotPolicy::default(),
            RouteSelection::LeastBusy,
            0,
        )
        .unwrap();
        let first_session = org
            .create_session(&actor, Some(agent), "first", false)
            .unwrap();
        let first = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "first",
                    shared: false,
                    approval: false,
                    key: "least-busy-ask-first",
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(first_session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, first.id);

        let second_session = org
            .create_session(&actor, Some(agent), "second", false)
            .unwrap();
        let second = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "ask before execution",
                    shared: false,
                    approval: false,
                    key: "least-busy-ask-second",
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(second_session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        assert!(org.claim().unwrap().is_none());
        let waiting = org.task(&actor, second.id).unwrap();
        assert_eq!(waiting.state, "awaiting_approval");
        let selected = org.route_snapshot_for_task(second.id).unwrap();
        assert_eq!(selected.links[1].mode, LinkMode::Ask);
        let selected_index: i64 = org
            .conn
            .query_row(
                "SELECT route_index FROM tasks WHERE id=?1",
                [second.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(selected_index, 1);
        let attempt_count: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE task_id=?1",
                [second.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(attempt_count, 0);
        org.approve(&actor, second.id).unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, second.id);
        assert_eq!(org.profile_for_task(second.id).unwrap().id, approval);
        assert_ne!(org.profile_for_task(second.id).unwrap().id, never);
    }

    #[test]
    fn per_task_deferrable_uses_least_busy_selection_even_on_fixed_agent_route() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let secondary = org
            .create_profile(&actor, "deferrable-secondary", DriverKind::Mock, false)
            .unwrap()
            .id;
        org.set_agent_route_selection(
            &actor,
            agent,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(secondary, LinkMode::Auto),
            ],
            BotPolicy::default(),
            RouteSelection::Fixed,
            0,
        )
        .unwrap();
        let active = org
            .enqueue(
                &actor,
                "occupy the primary profile",
                false,
                false,
                "deferrable-active",
            )
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, active.id);
        assert_eq!(org.route_for_running_task(active.id).unwrap().1, 0);

        let request = EnqueueRequest {
            input: "choose an idle profile",
            shared: false,
            approval: false,
            key: "deferrable-task",
            execution: &Execution::Mock,
            agent_id: Some(agent),
            session_id: None,
            channel_id: None,
        };
        let waiting = org
            .enqueue_request_with_deferrable(&actor, &request, true)
            .unwrap();
        assert!(waiting.deferrable);
        assert!(matches!(
            org.enqueue_request_with_deferrable(&actor, &request, false),
            Err(crate::Error::Conflict)
        ));
        assert_eq!(org.claim().unwrap().unwrap().id, waiting.id);
        assert_eq!(org.route_for_running_task(waiting.id).unwrap().1, 1);
        assert_eq!(org.profile_for_task(waiting.id).unwrap().id, secondary);
        assert!(!org.task(&actor, active.id).unwrap().deferrable);

        let queued_request = EnqueueRequest {
            input: "wait until a profile is idle",
            shared: false,
            approval: false,
            key: "deferrable-wait",
            execution: &Execution::Mock,
            agent_id: Some(agent),
            session_id: None,
            channel_id: None,
        };
        let queued = org
            .enqueue_request_with_deferrable(&actor, &queued_request, true)
            .unwrap();
        assert!(org.claim().unwrap().is_none());
        assert_eq!(org.task(&actor, queued.id).unwrap().state, "queued");
        let attempt_count: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM execution_attempts WHERE task_id=?1",
                [queued.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            attempt_count, 0,
            "a deferrable wait must not create an attempt"
        );
        org.complete(active.id, "primary is idle").unwrap();
        org.conn
            .execute(
                "UPDATE tasks SET not_before=0 WHERE id=?1",
                [queued.id.to_string()],
            )
            .unwrap();
        assert_eq!(org.claim().unwrap().unwrap().id, queued.id);
        assert_eq!(org.route_for_running_task(queued.id).unwrap().1, 0);
    }

    #[test]
    fn least_used_ask_link_requires_approval_and_stays_selected_after_restart() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let primary = org
            .create_profile(&actor, "ask-primary", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        let ask_profile = org
            .create_profile(&actor, "ask-secondary", DriverKind::CodexCli, false)
            .unwrap()
            .id;
        let agent = org.create_agent(&actor, "ask-agent", primary).unwrap();
        let seed = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "seed primary",
                    shared: false,
                    approval: false,
                    key: "ask-seed",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();
        org.complete(seed.id, "complete").unwrap();
        org.set_agent_route_selection(
            &actor,
            agent.id,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(ask_profile, LinkMode::Ask),
            ],
            BotPolicy::default(),
            RouteSelection::LeastUsed,
            0,
        )
        .unwrap();
        let pending = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "least-used chooses the ask link",
                    shared: false,
                    approval: false,
                    key: "ask-selected",
                    execution: &Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        assert_eq!(pending.state, "queued");
        assert!(org.claim().unwrap().is_none());
        let awaiting = org.task(&actor, pending.id).unwrap();
        assert_eq!(awaiting.state, "awaiting_approval");
        assert!(matches!(
            org.route_for_running_task(pending.id),
            Err(Error::Conflict)
        ));
        let selected_index: i64 = org
            .conn
            .query_row(
                "SELECT route_index FROM tasks WHERE id=?1",
                [pending.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(selected_index, 1);
        org.approve(&actor, pending.id).unwrap();
        drop(org);

        let mut org = store.open(org_id).unwrap();
        let claimed = org.claim().unwrap().unwrap();
        assert_eq!(claimed.id, pending.id);
        assert_eq!(org.route_for_running_task(pending.id).unwrap().1, 1);
        assert_eq!(org.profile_for_task(pending.id).unwrap().id, ask_profile);
    }

    #[test]
    fn never_links_are_skipped_and_ask_links_wait_for_approval() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let backup = org
            .create_profile(&actor, "ask-fallback", DriverKind::Mock, false)
            .unwrap()
            .id;
        org.set_agent_route(
            &actor,
            agent,
            vec![
                ChainLink::new(primary, LinkMode::Never),
                ChainLink::new(backup, LinkMode::Ask),
            ],
            BotPolicy::default(),
            0,
        )
        .unwrap();
        let task = org
            .enqueue(
                &actor,
                "approval before fallback",
                false,
                false,
                "ask-fallback",
            )
            .unwrap();
        assert_eq!(task.state, "awaiting_approval");
        org.approve(&actor, task.id).unwrap();
        let claimed = org.claim().unwrap().unwrap();
        assert_eq!(
            claimed.profile_id, primary,
            "task keeps the original agent profile identity"
        );
        assert_eq!(org.profile_for_task(task.id).unwrap().id, backup);
        org.complete(task.id, "approved fallback answer").unwrap();
        assert_eq!(
            org.task(&actor, task.id).unwrap().output.as_deref(),
            Some("approved fallback answer")
        );
    }

    #[test]
    fn policy_route_advance_is_atomic_and_preserves_task_identity() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let agent = org.agents(&actor).unwrap()[0].id;
        let primary = org.agents(&actor).unwrap()[0].profile_id;
        let skipped = org
            .create_profile(&actor, "policy-skipped", DriverKind::Mock, false)
            .unwrap()
            .id;
        let never = org
            .create_profile(&actor, "never-link", DriverKind::Mock, false)
            .unwrap()
            .id;
        let ask = org
            .create_profile(&actor, "policy-ask", DriverKind::Mock, false)
            .unwrap()
            .id;
        org.set_agent_route(
            &actor,
            agent,
            vec![
                ChainLink::new(primary, LinkMode::Auto),
                ChainLink::new(skipped, LinkMode::Auto),
                ChainLink::new(never, LinkMode::Never),
                ChainLink::new(ask, LinkMode::Ask),
            ],
            BotPolicy::default(),
            0,
        )
        .unwrap();
        let session = org
            .create_session(&actor, Some(agent), "Policy route identity", false)
            .unwrap();
        let task = org
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "keep this turn stable",
                    shared: false,
                    approval: false,
                    key: "policy-route-advance",
                    execution: &Execution::Mock,
                    agent_id: Some(agent),
                    session_id: Some(session.id),
                    channel_id: None,
                },
            )
            .unwrap();
        org.claim().unwrap().unwrap();

        let identity_before: (String, String, String, Option<String>, String) = org
            .conn
            .query_row(
                "SELECT id,agent_id,profile_id,session_id,route_snapshot FROM tasks WHERE id=?1",
                [task.id.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .unwrap();
        let (snapshot, current_index) = org.route_for_running_task(task.id).unwrap();
        assert_eq!(current_index, 0);
        assert_eq!(snapshot.links.len(), 4);
        assert!(matches!(
            org.advance_route_to(task.id, 0),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            org.advance_route_to(task.id, 2),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            org.advance_route_to(task.id, 4),
            Err(Error::InvalidInput)
        ));
        assert_eq!(org.route_for_running_task(task.id).unwrap().1, 0);

        org.advance_route_to(task.id, 3).unwrap();
        let waiting = org.task(&actor, task.id).unwrap();
        assert_eq!(waiting.state, "awaiting_approval");
        let deferred_state: String = org
            .conn
            .query_row(
                "SELECT state FROM execution_attempts WHERE task_id=?1",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(deferred_state, "deferred");
        assert_eq!(org.messages(&actor, session.id, None).unwrap().len(), 1);
        let identity_after: (String, String, String, Option<String>, String) = org
            .conn
            .query_row(
                "SELECT id,agent_id,profile_id,session_id,route_snapshot FROM tasks WHERE id=?1",
                [task.id.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(identity_after, identity_before);

        org.approve(&actor, task.id).unwrap();
        org.claim().unwrap().unwrap();
        assert_eq!(org.route_for_running_task(task.id).unwrap().1, 3);
        assert_eq!(org.profile_for_task(task.id).unwrap().id, ask);
        assert_eq!(org.messages(&actor, session.id, None).unwrap().len(), 1);
        let route_events: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE task_id=?1 AND data='policy_route'",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(route_events, 1);
    }
}
