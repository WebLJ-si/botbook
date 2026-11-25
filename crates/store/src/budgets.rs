//! Admin-managed observe-only token policy and rolling provider-reported usage.
use super::{OrgStore, audit, now, storage, validate_actor};
use botbook_core::{
    BudgetScope, Error, Principal, Result,
    budgets::{
        BudgetMode, ProfileUsagePattern, SevenDayTokenUsage, TokenBudgetPolicy,
        UsagePlannerSuggestion, WeeklyUsagePlanner, WeeklyUsageWindow,
    },
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

const WEEK_SECONDS: i64 = 7 * 24 * 60 * 60;
const PLANNER_WINDOWS: usize = 4;
const MAX_PLANNER_PROFILES: i64 = 64;

fn scope_key(scope: BudgetScope) -> (&'static str, String) {
    match scope {
        BudgetScope::Organization => ("organization", "organization".to_owned()),
        BudgetScope::Agent(id) => ("agent", id.to_string()),
    }
}

impl OrgStore {
    /// Returns the configured observe-only policy, with revision zero and no limit by default.
    pub fn token_budget_policy(
        &self,
        actor: &Principal,
        scope: BudgetScope,
    ) -> Result<TokenBudgetPolicy> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let (kind, id) = scope_key(scope);
        if matches!(scope, BudgetScope::Agent(_)) {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                    [&id],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if !exists {
                return Err(Error::NotFound);
            }
        }
        let value: Option<(Option<i64>, i64)> = tx.query_row(
            "SELECT limit_tokens,revision FROM token_budget_policies WHERE scope_kind=?1 AND scope_id=?2",
            params![kind, id], |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional().map_err(storage)?;
        let (limit, revision) = value.unwrap_or((None, 0));
        Ok(TokenBudgetPolicy {
            scope,
            limit_tokens: limit.map(u64::try_from).transpose().map_err(storage)?,
            mode: BudgetMode::ObserveOnly,
            revision,
        })
    }

    /// Updates a policy with optimistic concurrency; policy changes are audited atomically.
    pub fn set_token_budget_policy(
        &mut self,
        actor: &Principal,
        scope: BudgetScope,
        limit_tokens: Option<u64>,
        expected_revision: i64,
    ) -> Result<TokenBudgetPolicy> {
        actor.write()?;
        actor.admin()?;
        if !(0..i64::MAX).contains(&expected_revision)
            || limit_tokens.is_some_and(|v| v == 0 || v > i64::MAX as u64)
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let (kind, id) = scope_key(scope);
        if let BudgetScope::Agent(agent) = scope {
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
        }
        let current: i64 = tx.query_row("SELECT COALESCE((SELECT revision FROM token_budget_policies WHERE scope_kind=?1 AND scope_id=?2),0)", params![kind,id], |r| r.get(0)).map_err(storage)?;
        if current != expected_revision {
            return Err(Error::Conflict);
        }
        if current == i64::MAX {
            return Err(Error::Conflict);
        }
        let revision = current + 1;
        tx.execute("INSERT INTO token_budget_policies(scope_kind,scope_id,limit_tokens,revision,updated_by) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(scope_kind,scope_id) DO UPDATE SET limit_tokens=excluded.limit_tokens,revision=excluded.revision,updated_by=excluded.updated_by", params![kind,id,limit_tokens.map(i64::try_from).transpose().map_err(|_| Error::InvalidInput)?,revision,actor.user_id.to_string()]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "token_budget.updated",
            &format!("{kind}:{id}"),
        )?;
        tx.commit().map_err(storage)?;
        Ok(TokenBudgetPolicy {
            scope,
            limit_tokens,
            mode: BudgetMode::ObserveOnly,
            revision,
        })
    }

    /// Counts only provider-reported input and output tokens from attempts started in the last seven days.
    pub fn seven_day_token_usage(
        &self,
        actor: &Principal,
        scope: BudgetScope,
    ) -> Result<SevenDayTokenUsage> {
        self.seven_day_token_usage_at(actor, scope, now()?)
    }

    /// Read-only four-window report with a bounded historical average forecast.
    /// Suggestions use only provider-reported counts and the explicit organization threshold.
    pub fn weekly_usage_planner(&self, actor: &Principal) -> Result<WeeklyUsagePlanner> {
        self.weekly_usage_planner_at(actor, now()?)
    }

    fn weekly_usage_planner_at(
        &self,
        actor: &Principal,
        generated_at: i64,
    ) -> Result<WeeklyUsagePlanner> {
        actor.admin()?;
        if generated_at <= 0 {
            return Err(Error::InvalidInput);
        }
        let windows = (0..PLANNER_WINDOWS)
            .map(|index| {
                let end_at = generated_at.saturating_sub(
                    WEEK_SECONDS.saturating_mul(i64::try_from(index).unwrap_or(i64::MAX)),
                );
                WeeklyUsageWindow {
                    start_at: end_at.saturating_sub(WEEK_SECONDS),
                    end_at,
                    observed_tokens: None,
                    measured_attempts: 0,
                    unmeasured_attempts: 0,
                }
            })
            .collect::<Vec<_>>();
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let limit: Option<i64> = tx
            .query_row(
                "SELECT limit_tokens FROM token_budget_policies WHERE scope_kind='organization' AND scope_id='organization'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?
            .flatten();

        let mut profiles = Vec::new();
        let mut statement = tx
            .prepare(
                "SELECT p.id,p.name,p.kind,
                 SUM(CASE WHEN e.started_at>=?1 AND e.started_at<?2 AND e.measurement='provider_reported' THEN e.input_tokens+e.output_tokens END),
                 COUNT(CASE WHEN e.started_at>=?1 AND e.started_at<?2 AND e.measurement='provider_reported' THEN e.id END),
                 COUNT(CASE WHEN e.started_at>=?1 AND e.started_at<?2 AND e.driver_kind NOT IN ('mock','mechanical') AND e.measurement<>'provider_reported' THEN e.id END),
                 SUM(CASE WHEN e.started_at>=?3 AND e.started_at<?4 AND e.measurement='provider_reported' THEN e.input_tokens+e.output_tokens END),
                 COUNT(CASE WHEN e.started_at>=?3 AND e.started_at<?4 AND e.measurement='provider_reported' THEN e.id END),
                 COUNT(CASE WHEN e.started_at>=?3 AND e.started_at<?4 AND e.driver_kind NOT IN ('mock','mechanical') AND e.measurement<>'provider_reported' THEN e.id END),
                 SUM(CASE WHEN e.started_at>=?5 AND e.started_at<?6 AND e.measurement='provider_reported' THEN e.input_tokens+e.output_tokens END),
                 COUNT(CASE WHEN e.started_at>=?5 AND e.started_at<?6 AND e.measurement='provider_reported' THEN e.id END),
                 COUNT(CASE WHEN e.started_at>=?5 AND e.started_at<?6 AND e.driver_kind NOT IN ('mock','mechanical') AND e.measurement<>'provider_reported' THEN e.id END),
                 SUM(CASE WHEN e.started_at>=?7 AND e.started_at<?8 AND e.measurement='provider_reported' THEN e.input_tokens+e.output_tokens END),
                 COUNT(CASE WHEN e.started_at>=?7 AND e.started_at<?8 AND e.measurement='provider_reported' THEN e.id END),
                 COUNT(CASE WHEN e.started_at>=?7 AND e.started_at<?8 AND e.driver_kind NOT IN ('mock','mechanical') AND e.measurement<>'provider_reported' THEN e.id END)
                 FROM profiles p LEFT JOIN execution_attempts e ON e.profile_id=p.id AND e.started_at>=?7 AND e.started_at<?2
                 GROUP BY p.id,p.name,p.kind ORDER BY p.name,p.id LIMIT ?9",
            )
            .map_err(storage)?;
        let mut rows = statement
            .query(params![
                windows[0].start_at,
                windows[0].end_at,
                windows[1].start_at,
                windows[1].end_at,
                windows[2].start_at,
                windows[2].end_at,
                windows[3].start_at,
                windows[3].end_at,
                MAX_PLANNER_PROFILES + 1
            ])
            .map_err(storage)?;
        while let Some(row) = rows.next().map_err(storage)? {
            let profile_id: String = row.get(0).map_err(storage)?;
            let mut profile_windows = Vec::with_capacity(PLANNER_WINDOWS);
            for (index, window) in windows.iter().enumerate() {
                let base = 3 + index * 3;
                let tokens: Option<i64> = row.get(base).map_err(storage)?;
                let measured: i64 = row.get(base + 1).map_err(storage)?;
                let unmeasured: i64 = row.get(base + 2).map_err(storage)?;
                profile_windows.push(WeeklyUsageWindow {
                    start_at: window.start_at,
                    end_at: window.end_at,
                    observed_tokens: tokens.map(u64::try_from).transpose().map_err(storage)?,
                    measured_attempts: u64::try_from(measured).map_err(storage)?,
                    unmeasured_attempts: u64::try_from(unmeasured).map_err(storage)?,
                });
            }
            profiles.push(ProfileUsagePattern {
                profile_id: super::uuid(profile_id)?,
                profile_name: row.get(1).map_err(storage)?,
                driver_kind: row.get(2).map_err(storage)?,
                windows: profile_windows,
            });
        }
        drop(rows);
        drop(statement);
        let profiles_truncated =
            profiles.len() > usize::try_from(MAX_PLANNER_PROFILES).unwrap_or(0);
        profiles.truncate(usize::try_from(MAX_PLANNER_PROFILES).map_err(storage)?);

        let current = &windows[0];
        let (observed, measured, unmeasured): (Option<i64>, i64, i64) = tx
            .query_row(
                "SELECT SUM(CASE WHEN measurement='provider_reported' THEN input_tokens+output_tokens END),
                 COUNT(CASE WHEN measurement='provider_reported' THEN 1 END),
                 COUNT(CASE WHEN driver_kind NOT IN ('mock','mechanical') AND measurement<>'provider_reported' THEN 1 END)
                 FROM execution_attempts WHERE started_at>=?1 AND started_at<?2",
                params![current.start_at, current.end_at],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(storage)?;
        let mut complete_prior_week_tokens = Vec::with_capacity(PLANNER_WINDOWS - 1);
        for window in windows.iter().skip(1) {
            let (week_observed, week_measured, week_unmeasured): (Option<i64>, i64, i64) = tx
                .query_row(
                    "SELECT SUM(CASE WHEN measurement='provider_reported' THEN input_tokens+output_tokens END),
                     COUNT(CASE WHEN measurement='provider_reported' THEN 1 END),
                     COUNT(CASE WHEN driver_kind NOT IN ('mock','mechanical') AND measurement<>'provider_reported' THEN 1 END)
                     FROM execution_attempts WHERE started_at>=?1 AND started_at<?2",
                    params![window.start_at, window.end_at],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(storage)?;
            if week_measured > 0
                && week_unmeasured == 0
                && let Some(tokens) = week_observed
            {
                complete_prior_week_tokens.push(u64::try_from(tokens).map_err(storage)?);
            }
        }
        tx.commit().map_err(storage)?;
        let observed_tokens = observed.map(u64::try_from).transpose().map_err(storage)?;
        let measured_attempts = u64::try_from(measured).map_err(storage)?;
        let unmeasured_attempts = u64::try_from(unmeasured).map_err(storage)?;
        let organization_window = WeeklyUsageWindow {
            start_at: current.start_at,
            end_at: current.end_at,
            observed_tokens,
            measured_attempts,
            unmeasured_attempts,
        };
        let measurement_complete = measured_attempts > 0 && unmeasured_attempts == 0;
        let organization_limit_tokens = limit.map(u64::try_from).transpose().map_err(storage)?;
        let configured_threshold_remaining_tokens = organization_limit_tokens
            .filter(|_| measurement_complete)
            .zip(observed_tokens)
            .map(|(limit, observed)| limit.saturating_sub(observed));
        let threshold_exceeded = organization_limit_tokens
            .filter(|_| measurement_complete)
            .zip(observed_tokens)
            .map(|(limit, observed)| observed > limit);
        let projected_need_tokens = if complete_prior_week_tokens.is_empty() {
            None
        } else {
            let total = complete_prior_week_tokens
                .iter()
                .try_fold(0_u128, |sum, tokens| sum.checked_add(u128::from(*tokens)));
            total
                .map(|sum| sum / complete_prior_week_tokens.len() as u128)
                .map(u64::try_from)
                .transpose()
                .map_err(storage)?
        };
        let suggestion = configured_threshold_remaining_tokens
            .zip(projected_need_tokens)
            .filter(|(remaining, projected)| remaining > projected)
            .map(|_| UsagePlannerSuggestion::ConfiguredTokenBudgetHeadroom);
        Ok(WeeklyUsagePlanner {
            generated_at,
            organization_limit_tokens,
            organization_window,
            configured_threshold_remaining_tokens,
            threshold_exceeded,
            suggestion,
            provider_quota_remaining: None,
            quota_percent: None,
            cost_eur: None,
            projected_need_tokens,
            profiles,
            profiles_truncated,
        })
    }

    fn seven_day_token_usage_at(
        &self,
        actor: &Principal,
        scope: BudgetScope,
        current: i64,
    ) -> Result<SevenDayTokenUsage> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let (sql, bind_agent): (&str, Option<String>) = match scope {
            BudgetScope::Organization => (
                "SELECT COALESCE(SUM(input_tokens + output_tokens),0) FROM execution_attempts WHERE measurement='provider_reported' AND started_at>=?1 AND started_at<=?2 AND input_tokens IS NOT NULL AND output_tokens IS NOT NULL",
                None,
            ),
            BudgetScope::Agent(agent) => {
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
                (
                    "SELECT COALESCE(SUM(input_tokens + output_tokens),0) FROM execution_attempts WHERE measurement='provider_reported' AND started_at>=?1 AND started_at<=?2 AND agent_id=?3 AND input_tokens IS NOT NULL AND output_tokens IS NOT NULL",
                    Some(agent.to_string()),
                )
            }
        };
        let lower = current.saturating_sub(7 * 24 * 60 * 60);
        let total: i64 = if let Some(agent) = bind_agent {
            tx.query_row(sql, params![lower, current, agent], |r| r.get(0))
                .map_err(storage)?
        } else {
            tx.query_row(sql, params![lower, current], |r| r.get(0))
                .map_err(storage)?
        };
        Ok(SevenDayTokenUsage {
            observed_tokens: u64::try_from(total).map_err(storage)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, Role, Scope, Secret, Uuid, usage::TokenUsage};

    fn provider_task(db: &mut OrgStore, owner: &Principal, key: &str) -> Uuid {
        let profile = db
            .create_profile(owner, key, DriverKind::CodexCli, false)
            .unwrap();
        let agent = db.create_agent(owner, key, profile.id).unwrap();
        let task = db.enqueue(owner, "fixture", false, false, key).unwrap();
        // Attach the explicit agent/profile while queued, then create a provider-reported attempt.
        db.conn
            .execute(
                "UPDATE tasks SET agent_id=?1,profile_id=?2 WHERE id=?3",
                params![
                    agent.id.to_string(),
                    profile.id.to_string(),
                    task.id.to_string()
                ],
            )
            .unwrap();
        db.claim().unwrap().unwrap();
        db.record_task_tokens(
            task.id,
            TokenUsage {
                input: 10,
                cached_input: 4,
                output: 3,
            },
        )
        .unwrap();
        agent.id
    }

    fn historical_attempt(
        db: &mut OrgStore,
        owner: &Principal,
        key: &str,
        started_at: i64,
        measured: bool,
    ) {
        let profile = db
            .create_profile(owner, key, DriverKind::CodexCli, false)
            .unwrap();
        let agent = db.create_agent(owner, key, profile.id).unwrap();
        let task = db
            .enqueue(owner, "synthetic planner fixture", false, false, key)
            .unwrap();
        let id = Uuid::new_v4();
        db.conn
            .execute(
                "INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement,input_tokens,cached_input_tokens,output_tokens) VALUES(?1,?2,?3,?4,'codex_cli','completed',?5,?6,?7,?8,?9,?10)",
                params![
                    id.to_string(),
                    task.id.to_string(),
                    agent.id.to_string(),
                    profile.id.to_string(),
                    started_at,
                    started_at + 1,
                    if measured { "provider_reported" } else { "unavailable" },
                    measured.then_some(10_i64),
                    measured.then_some(4_i64),
                    measured.then_some(7_i64),
                ],
            )
            .unwrap();
    }

    #[test]
    fn token_budget_policy_is_admin_only_revisioned_and_audited() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let org = BudgetScope::Organization;
        assert_eq!(db.token_budget_policy(&owner, org).unwrap().revision, 0);
        let saved = db
            .set_token_budget_policy(&owner, org, Some(1000), 0)
            .unwrap();
        assert_eq!(saved.mode, BudgetMode::ObserveOnly);
        assert_eq!(saved.revision, 1);
        assert!(matches!(
            db.set_token_budget_policy(&owner, org, Some(2000), 0),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.set_token_budget_policy(&owner, org, Some(0), 1),
            Err(Error::InvalidInput)
        ));
        let reader_token = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader_token).unwrap();
        assert!(matches!(
            db.set_token_budget_policy(&reader, org, Some(5), 1),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.token_budget_policy(&reader, org),
            Err(Error::Forbidden)
        ));
        assert!(db.verify_audit().is_ok());
    }

    #[test]
    fn rolling_usage_counts_only_recent_provider_reported_tokens_by_scope() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let agent = provider_task(&mut db, &owner, "budget-recent");
        assert_eq!(
            db.seven_day_token_usage(&owner, BudgetScope::Agent(agent))
                .unwrap()
                .observed_tokens,
            13
        );
        assert_eq!(
            db.seven_day_token_usage(&owner, BudgetScope::Organization)
                .unwrap()
                .observed_tokens,
            13
        );
        assert_eq!(
            db.seven_day_token_usage_at(
                &owner,
                BudgetScope::Agent(agent),
                now().unwrap() + 604_801
            )
            .unwrap()
            .observed_tokens,
            0
        );
        assert_eq!(
            db.seven_day_token_usage_at(
                &owner,
                BudgetScope::Organization,
                now().unwrap() + 604_801
            )
            .unwrap()
            .observed_tokens,
            0
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let _agent = provider_task(&mut db, &owner, "planner-measured");
        let generated_at = now().unwrap() + 10;
        historical_attempt(
            &mut db,
            &owner,
            "planner-historical",
            generated_at - WEEK_SECONDS - 10,
            true,
        );
        db.set_token_budget_policy(&owner, BudgetScope::Organization, Some(100), 0)
            .unwrap();

        let report = db.weekly_usage_planner_at(&owner, generated_at).unwrap();
        assert_eq!(report.organization_window.observed_tokens, Some(13));
        assert_eq!(report.organization_window.measured_attempts, 1);
        assert_eq!(report.organization_window.unmeasured_attempts, 0);
        assert_eq!(report.organization_limit_tokens, Some(100));
        assert_eq!(report.configured_threshold_remaining_tokens, Some(87));
        assert_eq!(report.projected_need_tokens, Some(17));
        assert_eq!(
            report.suggestion,
            Some(UsagePlannerSuggestion::ConfiguredTokenBudgetHeadroom)
        );
        assert!(report.provider_quota_remaining.is_none());
        assert!(report.quota_percent.is_none());
        assert!(report.cost_eur.is_none());
        assert_eq!(report.projected_need_tokens, Some(17));
        let profile = report
            .profiles
            .iter()
            .find(|profile| profile.profile_name == "planner-measured")
            .unwrap();
        assert_eq!(profile.windows.len(), PLANNER_WINDOWS);
        assert_eq!(profile.windows[0].observed_tokens, Some(13));
        assert_eq!(profile.windows[0].measured_attempts, 1);

        db.set_token_budget_policy(&owner, BudgetScope::Organization, Some(10), 1)
            .unwrap();
        let exceeded = db.weekly_usage_planner_at(&owner, generated_at).unwrap();
        assert_eq!(exceeded.threshold_exceeded, Some(true));
        assert_eq!(exceeded.configured_threshold_remaining_tokens, Some(0));
        assert_eq!(exceeded.suggestion, None);

        let shifted = db
            .weekly_usage_planner_at(&owner, generated_at + WEEK_SECONDS)
            .unwrap();
        assert_eq!(shifted.organization_window.observed_tokens, None);
        let shifted_profile = shifted
            .profiles
            .iter()
            .find(|profile| profile.profile_name == "planner-measured")
            .unwrap();
        assert_eq!(shifted_profile.windows[1].observed_tokens, Some(13));
        assert_eq!(
            shifted_profile.windows[1].start_at,
            shifted_profile.windows[1].end_at - WEEK_SECONDS
        );

        historical_attempt(&mut db, &owner, "planner-unmeasured", now().unwrap(), false);
        let incomplete = db.weekly_usage_planner_at(&owner, generated_at).unwrap();
        assert_eq!(incomplete.organization_window.observed_tokens, Some(13));
        assert_eq!(incomplete.organization_window.unmeasured_attempts, 1);
        assert_eq!(incomplete.configured_threshold_remaining_tokens, None);
        assert_eq!(incomplete.threshold_exceeded, None);
        assert_eq!(incomplete.suggestion, None);
    }

    #[test]
    fn weekly_planner_ignores_prior_weeks_with_unmeasured_attempts() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let generated_at = now().unwrap() + 10;
        let prior_week = generated_at - WEEK_SECONDS - 10;
        historical_attempt(
            &mut db,
            &owner,
            "planner-history-measured",
            prior_week,
            true,
        );
        historical_attempt(
            &mut db,
            &owner,
            "planner-history-unmeasured",
            prior_week + 1,
            false,
        );
        db.set_token_budget_policy(&owner, BudgetScope::Organization, Some(100), 0)
            .unwrap();

        let report = db.weekly_usage_planner_at(&owner, generated_at).unwrap();
        assert_eq!(report.projected_need_tokens, None);
        assert_eq!(report.suggestion, None);
    }

    #[test]
    fn weekly_planner_no_data_stays_unknown_and_profile_output_is_bounded() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        for index in 0..MAX_PLANNER_PROFILES {
            db.create_profile(
                &owner,
                &format!("planner-profile-{index:03}"),
                DriverKind::CodexCli,
                false,
            )
            .unwrap();
        }
        let report = db.weekly_usage_planner(&owner).unwrap();
        assert_eq!(report.profiles.len(), MAX_PLANNER_PROFILES as usize);
        assert!(report.profiles_truncated);
        assert!(report.organization_window.observed_tokens.is_none());
        assert_eq!(report.organization_window.measured_attempts, 0);
        assert_eq!(report.organization_window.unmeasured_attempts, 0);
        assert!(report.configured_threshold_remaining_tokens.is_none());
        assert!(report.suggestion.is_none());
        assert!(report.provider_quota_remaining.is_none());
        assert!(report.cost_eur.is_none());
        assert!(matches!(
            db.weekly_usage_planner_at(&owner, 0),
            Err(Error::InvalidInput)
        ));
    }
}
