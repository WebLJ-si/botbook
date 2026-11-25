//! Durable execution attempts. Missing observations never become quota or price estimates.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result, Uuid,
    usage::{
        ProfileTokenPricing, TokenPriceRates, TokenPriceSnapshot, TokenUsage, UsageAttempt,
        UsagePage,
    },
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub(super) fn start(tx: &Transaction<'_>, task: Uuid, profile: Uuid) -> Result<()> {
    let changed=tx.execute("INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,measurement,pricing_revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million) SELECT ?1,t.id,t.agent_id,p.id,CASE WHEN json_extract(t.execution,'$.kind')='mechanical' THEN 'mechanical' ELSE p.kind END,'running',?2,CASE WHEN json_extract(t.execution,'$.kind')='mechanical' OR p.kind='mock' THEN 'not_applicable' ELSE 'unavailable' END,rate.revision,rate.input_eur_micros_per_million,rate.cached_input_eur_micros_per_million,rate.output_eur_micros_per_million FROM tasks t JOIN profiles p ON p.id=?4 LEFT JOIN profile_token_prices rate ON rate.profile_id=p.id WHERE t.id=?3 AND t.state='running'",params![Uuid::new_v4().to_string(),now()?,task.to_string(),profile.to_string()]).map_err(storage)?;
    if changed != 1 {
        return Err(Error::Conflict);
    }
    Ok(())
}

const MAX_RATE_MICROS_PER_MILLION: u64 = 1_000_000_000_000;
type AttemptPricing = (
    String,
    String,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

fn parse_rate(value: &str) -> Result<u64> {
    let mut parts = value.split('.');
    let whole = parts.next().ok_or(Error::InvalidInput)?;
    let fraction = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 6
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Error::InvalidInput);
    }
    let whole = whole.parse::<u64>().map_err(|_| Error::InvalidInput)?;
    let fractional = if fraction.is_empty() {
        0
    } else {
        let digits = fraction.parse::<u64>().map_err(|_| Error::InvalidInput)?;
        digits
            .checked_mul(
                10u64.pow(u32::try_from(6 - fraction.len()).map_err(|_| Error::InvalidInput)?),
            )
            .ok_or(Error::InvalidInput)?
    };
    let micros = whole
        .checked_mul(1_000_000)
        .and_then(|value| value.checked_add(fractional))
        .ok_or(Error::InvalidInput)?;
    if micros > MAX_RATE_MICROS_PER_MILLION {
        return Err(Error::InvalidInput);
    }
    Ok(micros)
}

fn format_rate(micros: u64) -> String {
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

fn calculate_cost_eur(
    input: i64,
    cached: i64,
    output: i64,
    input_rate: Option<i64>,
    cached_rate: Option<i64>,
    output_rate: Option<i64>,
) -> Result<Option<String>> {
    let (Some(input_rate), Some(cached_rate), Some(output_rate)) =
        (input_rate, cached_rate, output_rate)
    else {
        return Ok(None);
    };
    let uncached = input.checked_sub(cached).ok_or(Error::Storage)?;
    if uncached < 0 || input_rate < 0 || cached_rate < 0 || output_rate < 0 {
        return Err(Error::Storage);
    }
    let numerator = u128::try_from(uncached)
        .map_err(storage)?
        .checked_mul(u128::try_from(input_rate).map_err(storage)?)
        .and_then(|value| {
            u128::try_from(cached)
                .ok()?
                .checked_mul(u128::try_from(cached_rate).ok()?)
                .and_then(|cached_cost| value.checked_add(cached_cost))
        })
        .and_then(|value| {
            u128::try_from(output)
                .ok()?
                .checked_mul(u128::try_from(output_rate).ok()?)
                .and_then(|output_cost| value.checked_add(output_cost))
        })
        .ok_or(Error::InvalidInput)?;
    // Rates are micro-EUR per million tokens. Round to the nearest micro-EUR before formatting.
    let cost_micros = numerator.checked_add(500_000).ok_or(Error::InvalidInput)? / 1_000_000;
    let euros = cost_micros / 1_000_000;
    let fractional = cost_micros % 1_000_000;
    Ok(Some(format!("{euros}.{fractional:06}")))
}

fn rates_from_row(
    revision: Option<i64>,
    input: Option<i64>,
    cached: Option<i64>,
    output: Option<i64>,
) -> Result<Option<TokenPriceSnapshot>> {
    match (revision, input, cached, output) {
        (None, None, None, None) => Ok(None),
        (Some(revision), Some(input), Some(cached), Some(output))
            if revision > 0 && input >= 0 && cached >= 0 && output >= 0 =>
        {
            Ok(Some(TokenPriceSnapshot {
                revision,
                rates: TokenPriceRates {
                    input_eur_per_million: format_rate(u64::try_from(input).map_err(storage)?),
                    cached_input_eur_per_million: format_rate(
                        u64::try_from(cached).map_err(storage)?,
                    ),
                    output_eur_per_million: format_rate(u64::try_from(output).map_err(storage)?),
                },
            }))
        }
        _ => Err(Error::Storage),
    }
}

fn profile_pricing(
    profile_id: Uuid,
    revision: i64,
    input: u64,
    cached: u64,
    output: u64,
) -> ProfileTokenPricing {
    ProfileTokenPricing {
        profile_id,
        revision,
        rates: Some(TokenPriceRates {
            input_eur_per_million: format_rate(input),
            cached_input_eur_per_million: format_rate(cached),
            output_eur_per_million: format_rate(output),
        }),
    }
}

pub(super) fn finish(tx: &Transaction<'_>, task: Uuid, state: &str) -> Result<()> {
    if !matches!(state, "completed" | "failed" | "deferred") {
        return Err(Error::InvalidInput);
    }
    // Legacy running tasks may predate the ledger. Never fabricate historical measurements.
    tx.execute("UPDATE execution_attempts SET state=?1,finished_at=?2 WHERE task_id=?3 AND state='running'",params![state,now()?,task.to_string()]).map_err(storage)?;
    Ok(())
}

pub(super) fn recover(tx: &Transaction<'_>) -> Result<()> {
    let changed=tx.execute("UPDATE execution_attempts SET state='interrupted',finished_at=?1 WHERE state='running'",[now()?]).map_err(storage)?;
    if changed > 0 {
        audit(tx, "daemon", "usage.interrupted", &changed.to_string())?;
    }
    Ok(())
}

impl OrgStore {
    /// Worker-only observed values, before publication. A later publication failure or restart
    /// must not discard an already observed provider cost signal. This grants no user authority.
    pub fn record_task_tokens(&mut self, task: Uuid, tokens: TokenUsage) -> Result<()> {
        if tokens.cached_input > tokens.input {
            return Err(Error::InvalidInput);
        }
        let input = i64::try_from(tokens.input).map_err(|_| Error::InvalidInput)?;
        let cached = i64::try_from(tokens.cached_input).map_err(|_| Error::InvalidInput)?;
        let output = i64::try_from(tokens.output).map_err(|_| Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let old: Option<AttemptPricing> = tx
            .query_row(
                "SELECT id,driver_kind,input_tokens,cached_input_tokens,output_tokens,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million FROM execution_attempts WHERE task_id=?1 AND state='running'",
                [task.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?;
        let (id, kind, old_input, old_cached, old_output, input_rate, cached_rate, output_rate) =
            old.ok_or(Error::Conflict)?;
        if !matches!(
            kind.as_str(),
            "codex_cli" | "claude_cli" | "openai_endpoint"
        ) {
            return Err(Error::InvalidInput);
        }
        if old_input.is_some() {
            return if (old_input, old_cached, old_output)
                == (Some(input), Some(cached), Some(output))
            {
                Ok(())
            } else {
                Err(Error::Conflict)
            };
        }
        let cost = calculate_cost_eur(input, cached, output, input_rate, cached_rate, output_rate)?;
        tx.execute("UPDATE execution_attempts SET measurement='provider_reported',input_tokens=?1,cached_input_tokens=?2,output_tokens=?3,cost_eur=?4 WHERE id=?5",params![input,cached,output,cost,id]).map_err(storage)?;
        audit(&tx, "daemon", "task.usage_observed", &id)?;
        tx.commit().map_err(storage)
    }

    pub fn profile_token_pricing(
        &self,
        actor: &Principal,
        profile: Uuid,
    ) -> Result<ProfileTokenPricing> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM profiles WHERE id=?1)",
                [profile.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let configured: Option<(i64, i64, i64, i64)> = tx
            .query_row(
                "SELECT revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million FROM profile_token_prices WHERE profile_id=?1",
                [profile.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(storage)?;
        match configured {
            None => Ok(ProfileTokenPricing {
                profile_id: profile,
                revision: 0,
                rates: None,
            }),
            Some((revision, input, cached, output))
                if revision > 0 && input >= 0 && cached >= 0 && output >= 0 =>
            {
                Ok(profile_pricing(
                    profile,
                    revision,
                    u64::try_from(input).map_err(storage)?,
                    u64::try_from(cached).map_err(storage)?,
                    u64::try_from(output).map_err(storage)?,
                ))
            }
            Some(_) => Err(Error::Storage),
        }
    }

    pub fn set_profile_token_pricing(
        &mut self,
        actor: &Principal,
        profile: Uuid,
        rates: TokenPriceRates,
        expected_revision: i64,
    ) -> Result<ProfileTokenPricing> {
        actor.write()?;
        actor.admin()?;
        if !(0..i64::MAX).contains(&expected_revision) {
            return Err(Error::InvalidInput);
        }
        let input = parse_rate(&rates.input_eur_per_million)?;
        let cached = parse_rate(&rates.cached_input_eur_per_million)?;
        let output = parse_rate(&rates.output_eur_per_million)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM profiles WHERE id=?1)",
                [profile.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let current: i64 = tx
            .query_row(
                "SELECT COALESCE((SELECT revision FROM profile_token_prices WHERE profile_id=?1),0)",
                [profile.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if current != expected_revision || current == i64::MAX {
            return Err(Error::Conflict);
        }
        let revision = current + 1;
        tx.execute(
            "INSERT INTO profile_token_prices(profile_id,revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million,updated_by) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(profile_id) DO UPDATE SET revision=excluded.revision,input_eur_micros_per_million=excluded.input_eur_micros_per_million,cached_input_eur_micros_per_million=excluded.cached_input_eur_micros_per_million,output_eur_micros_per_million=excluded.output_eur_micros_per_million,updated_by=excluded.updated_by",
            params![profile.to_string(), revision, i64::try_from(input).map_err(|_| Error::InvalidInput)?, i64::try_from(cached).map_err(|_| Error::InvalidInput)?, i64::try_from(output).map_err(|_| Error::InvalidInput)?, actor.user_id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "profile_token_pricing.updated",
            &profile.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(profile_pricing(profile, revision, input, cached, output))
    }

    pub fn profile_usage(
        &self,
        actor: &Principal,
        profile: Uuid,
        before: Option<i64>,
    ) -> Result<UsagePage> {
        self.usage_page(actor, profile, before, true)
    }
    pub fn agent_usage(
        &self,
        actor: &Principal,
        agent: Uuid,
        before: Option<i64>,
    ) -> Result<UsagePage> {
        self.usage_page(actor, agent, before, false)
    }
    fn usage_page(
        &self,
        actor: &Principal,
        resource: Uuid,
        before: Option<i64>,
        profile: bool,
    ) -> Result<UsagePage> {
        actor.admin()?;
        if before.is_some_and(|value| value <= 0) {
            return Err(Error::InvalidInput);
        }
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                if profile {
                    "SELECT EXISTS(SELECT 1 FROM profiles WHERE id=?1)"
                } else {
                    "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)"
                },
                [resource.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(Error::NotFound);
        }
        let condition = if profile { "profile_id" } else { "agent_id" };
        // The column name is an internal constant, never caller-supplied SQL.
        let sql = format!(
            "SELECT sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement,input_tokens,cached_input_tokens,output_tokens,pricing_revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million,cost_eur FROM execution_attempts WHERE {condition}=?1 AND (?2 IS NULL OR sequence<?2) ORDER BY sequence DESC LIMIT 101"
        );
        let mut statement = tx.prepare(&sql).map_err(storage)?;
        let mut rows = statement
            .query(params![resource.to_string(), before])
            .map_err(storage)?;
        let mut attempts = Vec::new();
        while let Some(row) = rows.next().map_err(storage)? {
            let counts: (Option<i64>, Option<i64>, Option<i64>) = (
                row.get(10).map_err(storage)?,
                row.get(11).map_err(storage)?,
                row.get(12).map_err(storage)?,
            );
            let tokens = match counts {
                (Some(input), Some(cached_input), Some(output)) => Some(TokenUsage {
                    input: u64::try_from(input).map_err(storage)?,
                    cached_input: u64::try_from(cached_input).map_err(storage)?,
                    output: u64::try_from(output).map_err(storage)?,
                }),
                (None, None, None) => None,
                _ => return Err(Error::Storage),
            };
            let pricing = rates_from_row(
                row.get(13).map_err(storage)?,
                row.get(14).map_err(storage)?,
                row.get(15).map_err(storage)?,
                row.get(16).map_err(storage)?,
            )?;
            attempts.push(UsageAttempt {
                sequence: row.get(0).map_err(storage)?,
                id: uuid(row.get(1).map_err(storage)?)?,
                task_id: uuid(row.get(2).map_err(storage)?)?,
                agent_id: uuid(row.get(3).map_err(storage)?)?,
                profile_id: uuid(row.get(4).map_err(storage)?)?,
                driver_kind: row.get(5).map_err(storage)?,
                state: row.get(6).map_err(storage)?,
                started_at: row.get(7).map_err(storage)?,
                finished_at: row.get(8).map_err(storage)?,
                measurement: row.get(9).map_err(storage)?,
                tokens,
                pricing,
                quota_percent: None,
                cost_eur: row.get(17).map_err(storage)?,
            });
        }
        let next_before = if attempts.len() > 100 {
            attempts.pop();
            attempts.last().map(|attempt| attempt.sequence)
        } else {
            None
        };
        Ok(UsagePage {
            attempts,
            next_before,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, EnqueueRequest, Execution, Role, Scope, Secret};

    fn cli_task(db: &mut OrgStore, owner: &Principal, key: &str) -> botbook_core::Task {
        let profile = db
            .create_profile(owner, key, DriverKind::CodexCli, false)
            .unwrap();
        let agent = db.create_agent(owner, key, profile.id).unwrap();
        db.enqueue_request(
            owner,
            &EnqueueRequest {
                input: "private synthetic input",
                shared: false,
                approval: false,
                key,
                execution: &Execution::Agent,
                agent_id: Some(agent.id),
                session_id: None,
                channel_id: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn profile_pricing_is_admin_revisioned_and_snapshotted_per_attempt() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let task = cli_task(&mut db, &owner, "priced-one");
        let rates = TokenPriceRates {
            input_eur_per_million: "3".into(),
            cached_input_eur_per_million: "1.5".into(),
            output_eur_per_million: "15.000001".into(),
        };
        let first = db
            .set_profile_token_pricing(&owner, task.profile_id, rates, 0)
            .unwrap();
        assert_eq!(first.revision, 1);
        assert_eq!(
            first.rates.as_ref().unwrap().input_eur_per_million,
            "3.000000"
        );
        assert!(matches!(
            db.set_profile_token_pricing(
                &owner,
                task.profile_id,
                TokenPriceRates {
                    input_eur_per_million: "3".into(),
                    cached_input_eur_per_million: "1".into(),
                    output_eur_per_million: "2".into(),
                },
                0,
            ),
            Err(Error::Conflict)
        ));
        db.claim().unwrap().unwrap();
        db.record_task_tokens(
            task.id,
            TokenUsage {
                input: 1_000_000,
                cached_input: 200_000,
                output: 500_000,
            },
        )
        .unwrap();
        db.complete(task.id, "synthetic answer").unwrap();
        let first_attempt = db
            .profile_usage(&owner, task.profile_id, None)
            .unwrap()
            .attempts
            .remove(0);
        assert_eq!(first_attempt.cost_eur.as_deref(), Some("10.200001"));
        assert_eq!(first_attempt.pricing.as_ref().unwrap().revision, 1);
        assert_eq!(
            first_attempt
                .pricing
                .as_ref()
                .unwrap()
                .rates
                .output_eur_per_million,
            "15.000001"
        );

        let revised = db
            .set_profile_token_pricing(
                &owner,
                task.profile_id,
                TokenPriceRates {
                    input_eur_per_million: "10".into(),
                    cached_input_eur_per_million: "2".into(),
                    output_eur_per_million: "20".into(),
                },
                1,
            )
            .unwrap();
        assert_eq!(revised.revision, 2);
        drop(db);

        let reopened = store.open(org_id).unwrap();
        let owner = reopened.authenticate(&token).unwrap();
        let page = reopened
            .profile_usage(&owner, task.profile_id, None)
            .unwrap();
        assert_eq!(page.attempts[0].cost_eur.as_deref(), Some("10.200001"));
        assert_eq!(page.attempts[0].pricing.as_ref().unwrap().revision, 1);
        assert_eq!(
            reopened
                .profile_token_pricing(&owner, task.profile_id)
                .unwrap()
                .revision,
            2
        );
        reopened.verify_audit().unwrap();
    }

    #[test]
    fn profile_pricing_rejects_non_admin_and_invalid_decimal_rates() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(&owner, "priced", DriverKind::CodexCli, false)
            .unwrap();
        let reader_token = db
            .create_user(
                &owner,
                "pricing-reader",
                &Secret::new("pricing reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader_token).unwrap();
        assert!(matches!(
            db.set_profile_token_pricing(
                &reader,
                profile.id,
                TokenPriceRates {
                    input_eur_per_million: "1".into(),
                    cached_input_eur_per_million: "0.5".into(),
                    output_eur_per_million: "2".into(),
                },
                0,
            ),
            Err(Error::Forbidden)
        ));
        for invalid in ["-1", "1e2", "1.1234567", " 1", "1000001"] {
            assert!(matches!(parse_rate(invalid), Err(Error::InvalidInput)));
        }
        assert_eq!(
            db.profile_token_pricing(&owner, profile.id)
                .unwrap()
                .revision,
            0
        );
    }

    #[test]
    fn claimed_mock_attempts_have_no_fabricated_quota_price_or_token_measurement() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let task = db
            .enqueue(&owner, "private synthetic input", false, false, "mock")
            .unwrap();
        assert!(
            db.agent_usage(&owner, task.agent_id, None)
                .unwrap()
                .attempts
                .is_empty()
        );
        db.claim().unwrap().unwrap();
        assert!(matches!(
            db.record_task_tokens(
                task.id,
                TokenUsage {
                    input: 1,
                    cached_input: 0,
                    output: 1
                }
            ),
            Err(Error::InvalidInput)
        ));
        db.complete(task.id, "private synthetic answer").unwrap();
        let page = db.profile_usage(&owner, task.profile_id, None).unwrap();
        assert_eq!(page.attempts.len(), 1);
        let attempt = &page.attempts[0];
        assert_eq!(attempt.state, "completed");
        assert_eq!(attempt.measurement, "not_applicable");
        assert!(
            attempt.tokens.is_none()
                && attempt.pricing.is_none()
                && attempt.cost_eur.is_none()
                && attempt.quota_percent.is_none()
        );
        assert!(attempt.finished_at.is_some());
        let serialized = serde_json::to_string(&page).unwrap();
        assert!(!serialized.contains("private synthetic"));
        assert!(serialized.contains("\"tokens\":null"));
        db.verify_audit().unwrap();
    }

    #[test]
    fn observed_tokens_are_immutable_and_survive_failed_publication_and_restart() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let task = cli_task(&mut db, &owner, "observed");
        db.claim().unwrap().unwrap();
        let measured = TokenUsage {
            input: 100,
            cached_input: 40,
            output: 7,
        };
        db.record_task_tokens(task.id, measured).unwrap();
        db.record_task_tokens(task.id, measured).unwrap();
        assert!(matches!(
            db.record_task_tokens(
                task.id,
                TokenUsage {
                    output: 8,
                    ..measured
                }
            ),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.record_task_tokens(
                task.id,
                TokenUsage {
                    input: u64::MAX,
                    ..measured
                }
            ),
            Err(Error::InvalidInput)
        ));
        db.fail(task.id, &Error::Forbidden).unwrap();
        drop(db);
        let db = store.open(id).unwrap();
        let page = db.agent_usage(&owner, task.agent_id, None).unwrap();
        assert_eq!(page.attempts[0].tokens, Some(measured));
        assert_eq!(page.attempts[0].state, "failed");
        assert_eq!(page.attempts[0].measurement, "provider_reported");
        assert!(page.attempts[0].quota_percent.is_none() && page.attempts[0].cost_eur.is_none());
        db.verify_audit().unwrap();
    }

    #[test]
    fn interrupted_and_deferred_attempts_remain_distinct_on_reexecution() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let task = cli_task(&mut db, &owner, "interrupted");
        db.claim().unwrap().unwrap();
        let measured = TokenUsage {
            input: 9,
            cached_input: 0,
            output: 2,
        };
        db.record_task_tokens(task.id, measured).unwrap();
        assert_eq!(db.recover().unwrap(), 1);
        db.claim().unwrap().unwrap();
        db.defer_busy_profile(task.id).unwrap();
        db.conn
            .execute(
                "UPDATE tasks SET not_before=0 WHERE id=?1",
                [task.id.to_string()],
            )
            .unwrap();
        db.claim().unwrap().unwrap();
        db.fail(task.id, &Error::DriverUnavailable).unwrap();
        let page = db.profile_usage(&owner, task.profile_id, None).unwrap();
        assert_eq!(
            page.attempts
                .iter()
                .map(|entry| entry.state.as_str())
                .collect::<Vec<_>>(),
            ["failed", "deferred", "interrupted"]
        );
        assert!(
            page.attempts[..2]
                .iter()
                .all(|entry| entry.tokens.is_none() && entry.measurement == "unavailable")
        );
        assert_eq!(page.attempts[2].tokens, Some(measured));
        assert!(
            page.attempts
                .windows(2)
                .all(|pair| pair[0].id != pair[1].id)
        );
        assert_eq!(db.recover().unwrap(), 0);
        db.verify_audit().unwrap();
    }

    #[test]
    fn observation_and_finalization_roll_back_on_audit_failure() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let task = cli_task(&mut db, &owner, "atomic");
        db.claim().unwrap().unwrap();
        db.conn.execute_batch("CREATE TRIGGER reject_usage_audit BEFORE INSERT ON audit WHEN NEW.action='task.usage_observed' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        let measured = TokenUsage {
            input: 10,
            cached_input: 0,
            output: 2,
        };
        assert!(matches!(
            db.record_task_tokens(task.id, measured),
            Err(Error::Storage)
        ));
        assert!(
            db.profile_usage(&owner, task.profile_id, None)
                .unwrap()
                .attempts[0]
                .tokens
                .is_none()
        );
        db.conn
            .execute_batch("DROP TRIGGER reject_usage_audit")
            .unwrap();
        db.record_task_tokens(task.id, measured).unwrap();
        db.conn.execute_batch("CREATE TRIGGER reject_completion_audit BEFORE INSERT ON audit WHEN NEW.action='task.completed' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(matches!(
            db.complete(task.id, "answer"),
            Err(Error::Storage)
        ));
        let page = db.agent_usage(&owner, task.agent_id, None).unwrap();
        assert_eq!(page.attempts[0].state, "running");
        assert_eq!(page.attempts[0].tokens, Some(measured));
        db.conn
            .execute_batch("DROP TRIGGER reject_completion_audit")
            .unwrap();
        db.complete(task.id, "answer").unwrap();
        assert!(
            db.conn
                .execute(
                    "UPDATE execution_attempts SET input_tokens=11 WHERE task_id=?1",
                    [task.id.to_string()]
                )
                .is_err()
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn usage_pages_require_current_admin_authority_and_are_bounded_without_duplicates() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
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
        let mut task = None;
        for n in 0..105 {
            let queued = db
                .enqueue(&owner, "fixture", false, false, &format!("page-{n}"))
                .unwrap();
            db.claim().unwrap().unwrap();
            db.complete(queued.id, "fixture").unwrap();
            task = Some(queued);
        }
        let task = task.unwrap();
        assert!(matches!(
            db.agent_usage(&reader, task.agent_id, None),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.profile_usage(&owner, Uuid::new_v4(), None),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            db.agent_usage(&owner, task.agent_id, Some(0)),
            Err(Error::InvalidInput)
        ));
        let first = db.agent_usage(&owner, task.agent_id, None).unwrap();
        assert_eq!(first.attempts.len(), 100);
        let second = db
            .agent_usage(&owner, task.agent_id, first.next_before)
            .unwrap();
        assert_eq!(second.attempts.len(), 5);
        assert!(second.next_before.is_none());
        assert!(
            first
                .attempts
                .iter()
                .all(|left| second.attempts.iter().all(|right| left.id != right.id))
        );
        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [owner.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.profile_usage(&owner, task.profile_id, None),
            Err(Error::Unauthorized)
        ));
    }
}
