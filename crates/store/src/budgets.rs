//! Admin-managed observe-only token policy and rolling provider-reported usage.
use super::{OrgStore, audit, now, storage, validate_actor};
use botbook_core::{BudgetScope, Error, Principal, Result, budgets::*};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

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
}
