//! Durable execution attempts. Missing observations never become quota or price estimates.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result, Uuid,
    usage::{TokenUsage, UsageAttempt, UsagePage},
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub(super) fn start(tx: &Transaction<'_>, task: Uuid, profile: Uuid) -> Result<()> {
    let changed=tx.execute("INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,measurement) SELECT ?1,t.id,t.agent_id,p.id,CASE WHEN json_extract(t.execution,'$.kind')='mechanical' THEN 'mechanical' ELSE p.kind END,'running',?2,CASE WHEN json_extract(t.execution,'$.kind')='mechanical' OR p.kind='mock' THEN 'not_applicable' ELSE 'unavailable' END FROM tasks t JOIN profiles p ON p.id=?4 WHERE t.id=?3 AND t.state='running'",params![Uuid::new_v4().to_string(),now()?,task.to_string(),profile.to_string()]).map_err(storage)?;
    if changed != 1 {
        return Err(Error::Conflict);
    }
    Ok(())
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

type ObservationRow = (String, String, Option<i64>, Option<i64>, Option<i64>);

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
        let old:Option<ObservationRow>=tx.query_row("SELECT id,driver_kind,input_tokens,cached_input_tokens,output_tokens FROM execution_attempts WHERE task_id=?1 AND state='running'",[task.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional().map_err(storage)?;
        let (id, kind, old_input, old_cached, old_output) = old.ok_or(Error::Conflict)?;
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
        tx.execute("UPDATE execution_attempts SET measurement='provider_reported',input_tokens=?1,cached_input_tokens=?2,output_tokens=?3 WHERE id=?4",params![input,cached,output,id]).map_err(storage)?;
        audit(&tx, "daemon", "task.usage_observed", &id)?;
        tx.commit().map_err(storage)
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
            "SELECT sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement,input_tokens,cached_input_tokens,output_tokens FROM execution_attempts WHERE {condition}=?1 AND (?2 IS NULL OR sequence<?2) ORDER BY sequence DESC LIMIT 101"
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
                quota_percent: None,
                cost_eur: None,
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
