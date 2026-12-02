//! Durable metadata ledger for a future runner broker. This module never
//! launches or stops a workload and is not an independent authorization boundary.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result, Uuid,
    runner_lease::{
        RunnerCapabilityClaims, RunnerLease, RunnerLeaseCommand, RunnerLeaseStartDisposition,
        RunnerLeaseStartRequest, RunnerLeaseState, RunnerPolicyId,
    },
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct RunnerLeaseLedgerEntry {
    pub lease: RunnerLease,
    pub organization_id: Uuid,
    pub audience_id: Uuid,
    pub task_id: Uuid,
    pub attempt_id: Uuid,
    pub profile_id: Uuid,
    pub jti: Uuid,
    pub policy_id: RunnerPolicyId,
}

impl fmt::Debug for RunnerLeaseLedgerEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunnerLeaseLedgerEntry")
            .field("state", &self.lease.state)
            .field("revision", &self.lease.revision)
            .finish_non_exhaustive()
    }
}

fn state_key(state: RunnerLeaseState) -> &'static str {
    match state {
        RunnerLeaseState::Pending => "pending",
        RunnerLeaseState::Running => "running",
        RunnerLeaseState::Stopped => "stopped",
        RunnerLeaseState::Revoked => "revoked",
        RunnerLeaseState::Expired => "expired",
    }
}

fn parse_state(value: &str) -> Result<RunnerLeaseState> {
    match value {
        "pending" => Ok(RunnerLeaseState::Pending),
        "running" => Ok(RunnerLeaseState::Running),
        "stopped" => Ok(RunnerLeaseState::Stopped),
        "revoked" => Ok(RunnerLeaseState::Revoked),
        "expired" => Ok(RunnerLeaseState::Expired),
        _ => Err(Error::Storage),
    }
}

fn parse_policy(value: &str) -> Result<RunnerPolicyId> {
    match value {
        "bot_task_v1" => Ok(RunnerPolicyId::BotTaskV1),
        _ => Err(Error::Storage),
    }
}

fn row(tx: &Transaction<'_>, lease_id: Uuid) -> Result<Option<RunnerLeaseLedgerEntry>> {
    let stored = tx
        .query_row(
            "SELECT lease_id,organization_id,audience_id,task_id,attempt_id,profile_id,jti,
                    idempotency_key,claims_fingerprint,issued_at,expires_at,state,revision,policy_id
             FROM runner_lease_ledger WHERE lease_id=?1",
            [lease_id.to_string()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, String>(13)?,
                ))
            },
        )
        .optional()
        .map_err(storage)?;
    stored
        .map(
            |(
                lease_id,
                organization_id,
                audience_id,
                task_id,
                attempt_id,
                profile_id,
                jti,
                idempotency_key,
                claims_fingerprint,
                issued_at,
                expires_at,
                state,
                revision,
                policy_id,
            )| {
                Ok(RunnerLeaseLedgerEntry {
                    lease: RunnerLease {
                        lease_id: uuid(lease_id)?,
                        idempotency_key: uuid(idempotency_key)?,
                        claims_fingerprint: serde_json::from_value(serde_json::Value::String(
                            claims_fingerprint,
                        ))
                        .map_err(storage)?,
                        issued_at_unix_seconds: u64::try_from(issued_at).map_err(storage)?,
                        expires_at_unix_seconds: u64::try_from(expires_at).map_err(storage)?,
                        state: parse_state(&state)?,
                        revision: u64::try_from(revision).map_err(storage)?,
                    },
                    organization_id: uuid(organization_id)?,
                    audience_id: uuid(audience_id)?,
                    task_id: uuid(task_id)?,
                    attempt_id: uuid(attempt_id)?,
                    profile_id: uuid(profile_id)?,
                    jti: uuid(jti)?,
                    policy_id: parse_policy(&policy_id)?,
                })
            },
        )
        .transpose()
}

fn scope_for_task(tx: &Transaction<'_>, claims: &RunnerCapabilityClaims) -> Result<Uuid> {
    let (organization, creator, primary_profile, snapshot, route_index, task_state): (
        String,
        String,
        String,
        String,
        i64,
        String,
    ) = tx
        .query_row(
            "SELECT o.id,t.created_by,t.profile_id,t.route_snapshot,t.route_index,t.state
             FROM organization o CROSS JOIN tasks t WHERE t.id=?1 LIMIT 1",
            [claims.task_id.to_string()],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    if uuid(organization)? != claims.organization_id || task_state != "running" {
        return Err(Error::Forbidden);
    }
    let route: botbook_core::routing::AgentRouteConfig =
        serde_json::from_str(&snapshot).map_err(storage)?;
    let selected = if route.links.is_empty() {
        if route_index != 0 {
            return Err(Error::Conflict);
        }
        uuid(primary_profile)?
    } else {
        let index = usize::try_from(route_index).map_err(storage)?;
        let link = route.links.get(index).ok_or(Error::Conflict)?;
        if link.mode == botbook_core::routing::LinkMode::Never {
            return Err(Error::Conflict);
        }
        link.profile_id
    };
    if selected != claims.profile_id {
        return Err(Error::Forbidden);
    }
    super::profiles::authorize_profile_use(tx, uuid(creator)?, claims.profile_id)?;
    let attempt: Option<String> = tx
        .query_row(
            "SELECT id FROM execution_attempts
             WHERE task_id=?1 AND profile_id=?2 AND state='running'",
            params![claims.task_id.to_string(), claims.profile_id.to_string()],
            |r| r.get(0),
        )
        .optional()
        .map_err(storage)?;
    let attempt_id = attempt.map(uuid).transpose()?.ok_or(Error::Conflict)?;
    if attempt_id != claims.attempt_id {
        return Err(Error::Forbidden);
    }
    Ok(attempt_id)
}

fn ensure_actor(tx: &Transaction<'_>, actor: &Principal) -> Result<()> {
    actor.admin()?;
    validate_actor(tx, actor)
}

pub(super) fn recover(tx: &Transaction<'_>) -> Result<()> {
    let clock = now()?;
    let mut stmt = tx
        .prepare("SELECT lease_id FROM runner_lease_ledger WHERE state IN ('pending','running')")
        .map_err(storage)?;
    let lease_ids: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .map_err(storage)?
        .map(|r| r.map_err(storage))
        .collect::<Result<Vec<_>>>()?;
    drop(stmt);
    for lease_id in lease_ids {
        let changed = tx
            .execute(
                "UPDATE runner_lease_ledger
                 SET state='revoked',revision=revision+1,updated_at=MAX(updated_at,?1)
                 WHERE lease_id=?2 AND state IN ('pending','running')",
                params![clock, lease_id],
            )
            .map_err(storage)?;
        if changed == 1 {
            audit(tx, "daemon", "runner_lease.revoked", &lease_id)?;
        }
    }
    Ok(())
}

pub(super) fn revoke_active_for_task(tx: &Transaction<'_>, task_id: Uuid) -> Result<()> {
    let clock = now()?;
    let mut stmt = tx
        .prepare(
            "SELECT lease_id FROM runner_lease_ledger
             WHERE task_id=?1 AND state IN ('pending','running')",
        )
        .map_err(storage)?;
    let lease_ids: Vec<String> = stmt
        .query_map([task_id.to_string()], |r| r.get(0))
        .map_err(storage)?
        .map(|r| r.map_err(storage))
        .collect::<Result<Vec<_>>>()?;
    drop(stmt);
    for lease_id in lease_ids {
        let changed = tx
            .execute(
                "UPDATE runner_lease_ledger
                 SET state='revoked',revision=revision+1,updated_at=MAX(updated_at,?1)
                 WHERE lease_id=?2 AND state IN ('pending','running')",
                params![clock, lease_id],
            )
            .map_err(storage)?;
        if changed == 1 {
            audit(tx, "daemon", "runner_lease.revoked", &lease_id)?;
        }
    }
    Ok(())
}

impl OrgStore {
    /// Record a verified capability as pending metadata. The caller must verify
    /// the signed capability against a separately pinned trust root first. This
    /// method rechecks admin authority and task/profile/attempt scope in the same
    /// write transaction, but it is not a broker or an independent trust boundary.
    pub fn start_runner_lease(
        &mut self,
        actor: &Principal,
        request: &RunnerLeaseStartRequest,
        claims: &RunnerCapabilityClaims,
    ) -> Result<(RunnerLeaseLedgerEntry, RunnerLeaseStartDisposition)> {
        self.start_runner_lease_at(actor, request, claims, now()?)
    }

    fn start_runner_lease_at(
        &mut self,
        actor: &Principal,
        request: &RunnerLeaseStartRequest,
        claims: &RunnerCapabilityClaims,
        current: i64,
    ) -> Result<(RunnerLeaseLedgerEntry, RunnerLeaseStartDisposition)> {
        let current_u64 = u64::try_from(current).map_err(storage)?;
        validate_request_shape(request)?;
        if claims.request_fingerprint != request.claims_fingerprint
            || claims.issued_at_unix_seconds != request.issued_at_unix_seconds
            || claims.expires_at_unix_seconds != request.expires_at_unix_seconds
        {
            return Err(Error::Conflict);
        }
        validate_claim_shape(claims, current_u64)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        ensure_actor(&tx, actor)?;
        let organization: String = tx
            .query_row("SELECT id FROM organization LIMIT 1", [], |r| r.get(0))
            .map_err(storage)?;
        if uuid(organization)? != claims.organization_id {
            return Err(Error::Forbidden);
        }
        let attempt_id = scope_for_task(&tx, claims)?;
        let result =
            start_in_transaction(&tx, request, claims, attempt_id, current_u64, actor.user_id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    /// Read a tenant-local ledger record. No workload status is queried.
    pub fn runner_lease(
        &mut self,
        actor: &Principal,
        lease_id: Uuid,
    ) -> Result<RunnerLeaseLedgerEntry> {
        self.runner_lease_at(actor, lease_id, now()?)
    }

    fn runner_lease_at(
        &mut self,
        actor: &Principal,
        lease_id: Uuid,
        current: i64,
    ) -> Result<RunnerLeaseLedgerEntry> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        ensure_actor(&tx, actor)?;
        let mut lease = row(&tx, lease_id)?.ok_or(Error::NotFound)?;
        let current_u64 = u64::try_from(current).map_err(storage)?;
        if matches!(
            lease.lease.state,
            RunnerLeaseState::Pending | RunnerLeaseState::Running
        ) && current_u64 >= lease.lease.expires_at_unix_seconds
        {
            let expired = lease
                .lease
                .transition_at(RunnerLeaseCommand::Expire, current_u64)?;
            let changed = tx
                .execute(
                    "UPDATE runner_lease_ledger SET state='expired',revision=?1,updated_at=MAX(updated_at,?2)
                     WHERE lease_id=?3 AND revision=?4",
                    params![
                        i64::try_from(expired.revision).map_err(storage)?,
                        current,
                        lease_id.to_string(),
                        i64::try_from(lease.lease.revision).map_err(storage)?
                    ],
                )
                .map_err(storage)?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            audit(
                &tx,
                &actor.user_id.to_string(),
                "runner_lease.expired",
                &lease_id.to_string(),
            )?;
            lease = row(&tx, lease_id)?.ok_or(Error::Storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(lease)
    }

    /// Persist metadata transitions only. `MarkRunning` does not prove that a
    /// workload started; no runtime is queried or controlled by this module.
    pub fn transition_runner_lease(
        &mut self,
        actor: &Principal,
        lease_id: Uuid,
        expected_revision: u64,
        command: RunnerLeaseCommand,
    ) -> Result<RunnerLeaseLedgerEntry> {
        let current = now()?;
        self.transition_runner_lease_at(actor, lease_id, expected_revision, command, current)
    }

    fn transition_runner_lease_at(
        &mut self,
        actor: &Principal,
        lease_id: Uuid,
        expected_revision: u64,
        command: RunnerLeaseCommand,
        current: i64,
    ) -> Result<RunnerLeaseLedgerEntry> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        ensure_actor(&tx, actor)?;
        let current_u64 = u64::try_from(current).map_err(storage)?;
        let before = row(&tx, lease_id)?.ok_or(Error::NotFound)?;
        if before.lease.revision != expected_revision {
            return Err(Error::Conflict);
        }
        if command == RunnerLeaseCommand::MarkRunning {
            let attempt_running: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM tasks t
                        JOIN execution_attempts a ON a.task_id=t.id
                        WHERE t.id=?1 AND t.state='running'
                          AND a.id=?2 AND a.state='running'
                    )",
                    params![before.task_id.to_string(), before.attempt_id.to_string()],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if !attempt_running {
                return Err(Error::Conflict);
            }
        }
        let after = before.lease.transition_at(command, current_u64)?;
        if after != before.lease {
            let changed = tx
                .execute(
                    "UPDATE runner_lease_ledger SET state=?1,revision=?2,updated_at=MAX(updated_at,?3)
                     WHERE lease_id=?4 AND revision=?5",
                    params![
                        state_key(after.state),
                        i64::try_from(after.revision).map_err(storage)?,
                        current,
                        lease_id.to_string(),
                        i64::try_from(expected_revision).map_err(storage)?
                    ],
                )
                .map_err(storage)?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            let action = match after.state {
                RunnerLeaseState::Running => "runner_lease.marked_running",
                RunnerLeaseState::Stopped => "runner_lease.stopped",
                RunnerLeaseState::Revoked => "runner_lease.revoked",
                RunnerLeaseState::Expired => "runner_lease.expired",
                RunnerLeaseState::Pending => return Err(Error::Conflict),
            };
            audit(
                &tx,
                &actor.user_id.to_string(),
                action,
                &lease_id.to_string(),
            )?;
        }
        let saved = row(&tx, lease_id)?.ok_or(Error::Storage)?;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }
}

fn start_in_transaction(
    tx: &Transaction<'_>,
    request: &RunnerLeaseStartRequest,
    claims: &RunnerCapabilityClaims,
    attempt_id: Uuid,
    now_unix_seconds: u64,
    actor: Uuid,
) -> Result<(RunnerLeaseLedgerEntry, RunnerLeaseStartDisposition)> {
    if claims.policy_id != RunnerPolicyId::BotTaskV1 {
        return Err(Error::InvalidInput);
    }
    let existing_id: Option<String> = tx
        .query_row(
            "SELECT lease_id FROM runner_lease_ledger
             WHERE organization_id=?1 AND idempotency_key=?2",
            params![
                claims.organization_id.to_string(),
                request.idempotency_key.to_string()
            ],
            |r| r.get(0),
        )
        .optional()
        .map_err(storage)?;
    if let Some(existing_id) = existing_id {
        let existing = row(tx, uuid(existing_id)?)?.ok_or(Error::Storage)?;
        if existing.organization_id != claims.organization_id
            || existing.audience_id != claims.audience
            || existing.task_id != claims.task_id
            || existing.profile_id != claims.profile_id
            || existing.attempt_id != attempt_id
            || existing.jti != claims.jti
            || existing.policy_id != claims.policy_id
            || existing.lease.idempotency_key != request.idempotency_key
            || existing.lease.claims_fingerprint != request.claims_fingerprint
            || existing.lease.issued_at_unix_seconds != request.issued_at_unix_seconds
            || existing.lease.expires_at_unix_seconds != request.expires_at_unix_seconds
        {
            return Err(Error::Conflict);
        }
        if matches!(
            existing.lease.state,
            RunnerLeaseState::Pending | RunnerLeaseState::Running
        ) && now_unix_seconds >= existing.lease.expires_at_unix_seconds
        {
            let expired = existing
                .lease
                .transition_at(RunnerLeaseCommand::Expire, now_unix_seconds)?;
            let changed = tx
                .execute(
                    "UPDATE runner_lease_ledger SET state='expired',revision=?1,updated_at=MAX(updated_at,?2)
                     WHERE lease_id=?3 AND revision=?4",
                    params![
                        i64::try_from(expired.revision).map_err(storage)?,
                        i64::try_from(now_unix_seconds).map_err(storage)?,
                        existing.lease.lease_id.to_string(),
                        i64::try_from(existing.lease.revision).map_err(storage)?
                    ],
                )
                .map_err(storage)?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            audit(
                tx,
                &actor.to_string(),
                "runner_lease.expired",
                &existing.lease.lease_id.to_string(),
            )?;
            let saved = row(tx, existing.lease.lease_id)?.ok_or(Error::Storage)?;
            return Ok((saved, RunnerLeaseStartDisposition::Replayed));
        }
        return Ok((existing, RunnerLeaseStartDisposition::Replayed));
    }
    let jti_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM runner_lease_ledger WHERE organization_id=?1 AND jti=?2)",
            params![claims.organization_id.to_string(), claims.jti.to_string()],
            |r| r.get(0),
        )
        .map_err(storage)?;
    if jti_exists {
        return Err(Error::Conflict);
    }
    let active_for_attempt: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM runner_lease_ledger WHERE attempt_id=?1 AND state IN ('pending','running'))",
            [attempt_id.to_string()],
            |r| r.get(0),
        )
        .map_err(storage)?;
    if active_for_attempt {
        return Err(Error::Conflict);
    }
    let lease_id = Uuid::new_v4();
    let (lease, disposition) = RunnerLease::start_at(None, request, lease_id, now_unix_seconds)?;
    tx.execute(
        "INSERT INTO runner_lease_ledger(
            lease_id,organization_id,audience_id,task_id,attempt_id,profile_id,idempotency_key,jti,
            claims_fingerprint,policy_id,issued_at,expires_at,state,revision,created_at,updated_at
         ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'bot_task_v1',?10,?11,'pending',0,?12,?12)",
        params![
            lease.lease_id.to_string(),
            claims.organization_id.to_string(),
            claims.audience.to_string(),
            claims.task_id.to_string(),
            attempt_id.to_string(),
            claims.profile_id.to_string(),
            request.idempotency_key.to_string(),
            claims.jti.to_string(),
            request.claims_fingerprint.as_str(),
            i64::try_from(request.issued_at_unix_seconds).map_err(storage)?,
            i64::try_from(request.expires_at_unix_seconds).map_err(storage)?,
            i64::try_from(now_unix_seconds).map_err(storage)?,
        ],
    )
    .map_err(storage)?;
    audit(
        tx,
        &actor.to_string(),
        "runner_lease.pending_created",
        &lease.lease_id.to_string(),
    )?;
    let stored = row(tx, lease.lease_id)?.ok_or(Error::Storage)?;
    Ok((stored, disposition))
}

fn validate_request_shape(request: &RunnerLeaseStartRequest) -> Result<()> {
    if request.version != 1
        || request.idempotency_key.is_nil()
        || request.expires_at_unix_seconds <= request.issued_at_unix_seconds
        || request
            .expires_at_unix_seconds
            .checked_sub(request.issued_at_unix_seconds)
            .is_none_or(|ttl| ttl > botbook_core::runner_lease::MAX_RUNNER_LEASE_TTL_SECONDS)
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn validate_claim_shape(claims: &RunnerCapabilityClaims, now: u64) -> Result<()> {
    if claims.version != 2
        || claims.audience.is_nil()
        || claims.jti.is_nil()
        || claims.organization_id.is_nil()
        || claims.task_id.is_nil()
        || claims.attempt_id.is_nil()
        || claims.profile_id.is_nil()
        || claims.expires_at_unix_seconds <= claims.issued_at_unix_seconds
        || claims
            .expires_at_unix_seconds
            .checked_sub(claims.issued_at_unix_seconds)
            .is_none_or(|ttl| ttl > botbook_core::runner_lease::MAX_RUNNER_LEASE_TTL_SECONDS)
        || claims.issued_at_unix_seconds > now
    {
        return Err(Error::InvalidInput);
    }
    if claims.expires_at_unix_seconds > now {
        claims.validate_for(claims.audience, &claims.request_fingerprint, now)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{EnqueueRequest, Execution, runner_lease::RunnerClaimsFingerprint};

    struct Fixture {
        _dir: tempfile::TempDir,
        store: crate::Store,
        org_id: Uuid,
        token: botbook_core::Secret,
        actor: Principal,
        task_id: Uuid,
        claims: RunnerCapabilityClaims,
        request: RunnerLeaseStartRequest,
        now: i64,
    }

    fn fixture() -> Fixture {
        let (dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let task = db
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "runner metadata test",
                    shared: false,
                    approval: false,
                    key: "runner-ledger",
                    execution: &Execution::Agent,
                    agent_id: None,
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        let claimed = db.claim().unwrap().unwrap();
        assert_eq!(claimed.id, task.id);
        let active_attempt: String = db
            .conn
            .query_row(
                "SELECT id FROM execution_attempts WHERE task_id=?1 AND state='running'",
                [task.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let attempt_id = Uuid::parse_str(&active_attempt).unwrap();
        let now = now().unwrap();
        let issued_at = u64::try_from(now).unwrap();
        let fingerprint =
            RunnerClaimsFingerprint::parse(&format!("sha256:{}", "a".repeat(64))).unwrap();
        let request = RunnerLeaseStartRequest {
            version: 1,
            idempotency_key: Uuid::new_v4(),
            claims_fingerprint: fingerprint.clone(),
            issued_at_unix_seconds: issued_at,
            expires_at_unix_seconds: issued_at + 60,
        };
        let claims = RunnerCapabilityClaims {
            version: 2,
            audience: Uuid::new_v4(),
            jti: Uuid::new_v4(),
            organization_id: org_id,
            task_id: task.id,
            attempt_id,
            profile_id: task.profile_id,
            request_fingerprint: fingerprint,
            policy_id: RunnerPolicyId::BotTaskV1,
            issued_at_unix_seconds: issued_at,
            expires_at_unix_seconds: issued_at + 60,
        };
        assert!(matches!(task.execution, Execution::Agent));
        Fixture {
            _dir: dir,
            store,
            org_id,
            token,
            actor,
            task_id: task.id,
            claims,
            request,
            now,
        }
    }

    #[test]
    fn start_is_durable_and_exact_replay_returns_original_lease() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let (first, disposition) = db
            .start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
            .unwrap();
        assert_eq!(disposition, RunnerLeaseStartDisposition::Created);
        assert_eq!(first.lease.state, RunnerLeaseState::Pending);
        let active_attempt: String = db
            .conn
            .query_row(
                "SELECT id FROM execution_attempts WHERE task_id=?1 AND state='running'",
                [f.task_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(first.attempt_id, Uuid::parse_str(&active_attempt).unwrap());
        let audits = db.verify_audit().unwrap();
        drop(db);

        let mut reopened = f.store.open(f.org_id).unwrap();
        let actor = reopened.authenticate(&f.token).unwrap();
        let (replayed, disposition) = reopened
            .start_runner_lease_at(&actor, &f.request, &f.claims, f.now + 1)
            .unwrap();
        assert_eq!(disposition, RunnerLeaseStartDisposition::Replayed);
        assert_eq!(replayed, first);
        assert_eq!(reopened.verify_audit().unwrap(), audits);
    }

    #[test]
    fn changed_claims_or_reused_jti_conflict() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        db.start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
            .unwrap();

        let mut attempt_replay = f.claims.clone();
        attempt_replay.attempt_id = Uuid::new_v4();
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &f.request, &attempt_replay, f.now + 1),
            Err(Error::Forbidden)
        ));

        let mut changed = f.claims.clone();
        let new_fingerprint =
            RunnerClaimsFingerprint::parse(&format!("sha256:{}", "b".repeat(64))).unwrap();
        changed.request_fingerprint = new_fingerprint.clone();
        let mut changed_request = f.request.clone();
        changed_request.claims_fingerprint = new_fingerprint;
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &changed_request, &changed, f.now + 1),
            Err(Error::Conflict)
        ));

        let mut changed_time = f.request.clone();
        changed_time.expires_at_unix_seconds += 1;
        let mut changed_time_claims = f.claims.clone();
        changed_time_claims.expires_at_unix_seconds += 1;
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &changed_time, &changed_time_claims, f.now + 1),
            Err(Error::Conflict)
        ));

        let mut other_key = f.request.clone();
        other_key.idempotency_key = Uuid::new_v4();
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &other_key, &f.claims, f.now + 1),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn scope_and_live_actor_are_revalidated_inside_write() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let mut wrong_attempt = f.claims.clone();
        wrong_attempt.attempt_id = Uuid::new_v4();
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &f.request, &wrong_attempt, f.now),
            Err(Error::Forbidden)
        ));

        let mut wrong_profile = f.claims.clone();
        wrong_profile.profile_id = Uuid::new_v4();
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &f.request, &wrong_profile, f.now),
            Err(Error::Forbidden)
        ));

        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [f.actor.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now),
            Err(Error::Unauthorized)
        ));
        let count: i64 = db
            .conn
            .query_row("SELECT count(*) FROM runner_lease_ledger", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn stale_attempt_after_recovery_is_rejected() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();

        assert_eq!(db.recover().unwrap(), 1);
        let reclaimed = db.claim().unwrap().unwrap();
        assert_eq!(reclaimed.id, f.task_id);

        let active_attempt: String = db
            .conn
            .query_row(
                "SELECT id FROM execution_attempts WHERE task_id=?1 AND state='running'",
                [f.task_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_ne!(
            Uuid::parse_str(&active_attempt).unwrap(),
            f.claims.attempt_id
        );

        assert!(matches!(
            db.start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now),
            Err(Error::Forbidden)
        ));
        let leases: i64 = db
            .conn
            .query_row("SELECT count(*) FROM runner_lease_ledger", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(leases, 0);
    }

    #[test]
    fn ledger_entry_debug_omits_attempt_and_capability_identifiers() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let (entry, _) = db
            .start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
            .unwrap();

        let rendered = format!("{entry:?}");
        for sensitive in [
            entry.lease.lease_id,
            entry.lease.idempotency_key,
            entry.organization_id,
            entry.audience_id,
            entry.task_id,
            entry.attempt_id,
            entry.profile_id,
            entry.jti,
        ] {
            assert!(!rendered.contains(&sensitive.to_string()));
        }
        assert!(!rendered.contains(f.request.claims_fingerprint.as_str()));
        assert!(rendered.contains("state"));
        assert!(rendered.contains("revision"));
    }

    #[test]
    fn transitions_are_audited_cas_bound_and_survive_reopen() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let (created, _) = db
            .start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
            .unwrap();
        assert!(matches!(
            db.transition_runner_lease_at(
                &f.actor,
                created.lease.lease_id,
                1,
                RunnerLeaseCommand::MarkRunning,
                f.now + 1,
            ),
            Err(Error::Conflict)
        ));
        let running = db
            .transition_runner_lease_at(
                &f.actor,
                created.lease.lease_id,
                0,
                RunnerLeaseCommand::MarkRunning,
                f.now + 1,
            )
            .unwrap();
        assert_eq!(running.lease.state, RunnerLeaseState::Running);
        assert_eq!(running.lease.revision, 1);
        let revoked = db
            .transition_runner_lease_at(
                &f.actor,
                created.lease.lease_id,
                1,
                RunnerLeaseCommand::Revoke,
                f.now + 2,
            )
            .unwrap();
        assert_eq!(revoked.lease.state, RunnerLeaseState::Revoked);
        assert_eq!(revoked.lease.revision, 2);
        let audits = db.verify_audit().unwrap();
        let replay = db
            .transition_runner_lease_at(
                &f.actor,
                created.lease.lease_id,
                2,
                RunnerLeaseCommand::Revoke,
                f.now + 3,
            )
            .unwrap();
        assert_eq!(replay, revoked);
        assert_eq!(db.verify_audit().unwrap(), audits);
        assert!(matches!(
            db.transition_runner_lease_at(
                &f.actor,
                created.lease.lease_id,
                2,
                RunnerLeaseCommand::Stop,
                f.now + 3,
            ),
            Err(Error::Conflict)
        ));
        drop(db);
        let mut reopened = f.store.open(f.org_id).unwrap();
        assert_eq!(
            reopened
                .runner_lease(
                    &reopened.authenticate(&f.token).unwrap(),
                    created.lease.lease_id
                )
                .unwrap(),
            revoked
        );
    }

    #[test]
    fn exact_expiry_replay_persists_expired_state() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let mut request = f.request.clone();
        let mut claims = f.claims.clone();
        request.expires_at_unix_seconds = request.issued_at_unix_seconds + 3;
        claims.expires_at_unix_seconds = request.expires_at_unix_seconds;
        let (created, _) = db
            .start_runner_lease_at(&f.actor, &request, &claims, f.now)
            .unwrap();
        let (expired, disposition) = db
            .start_runner_lease_at(
                &f.actor,
                &request,
                &claims,
                i64::try_from(request.expires_at_unix_seconds).unwrap(),
            )
            .unwrap();
        assert_eq!(disposition, RunnerLeaseStartDisposition::Replayed);
        assert_eq!(expired.lease.lease_id, created.lease.lease_id);
        assert_eq!(expired.lease.state, RunnerLeaseState::Expired);
        assert_eq!(expired.lease.revision, 1);
        let stopped = db
            .transition_runner_lease_at(
                &f.actor,
                expired.lease.lease_id,
                1,
                RunnerLeaseCommand::Stop,
                i64::try_from(request.expires_at_unix_seconds + 1).unwrap(),
            )
            .unwrap();
        assert_eq!(stopped, expired);
    }

    #[test]
    fn reading_a_due_lease_persists_expiry_and_audits_once() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let (created, _) = db
            .start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
            .unwrap();
        let due_at = i64::try_from(f.request.expires_at_unix_seconds).unwrap();
        let expired = db
            .runner_lease_at(&f.actor, created.lease.lease_id, due_at)
            .unwrap();
        assert_eq!(expired.lease.state, RunnerLeaseState::Expired);
        assert_eq!(expired.lease.revision, 1);
        let audits = db.verify_audit().unwrap();
        let replay = db
            .runner_lease_at(&f.actor, created.lease.lease_id, due_at + 1)
            .unwrap();
        assert_eq!(replay, expired);
        assert_eq!(db.verify_audit().unwrap(), audits);
    }

    #[test]
    fn audit_failure_rolls_back_lease_creation() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        db.conn
            .execute_batch(
                "CREATE TRIGGER reject_runner_lease_audit BEFORE INSERT ON audit
             WHEN NEW.action='runner_lease.pending_created'
             BEGIN SELECT RAISE(ABORT,'fixture'); END;",
            )
            .unwrap();
        assert!(
            db.start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
                .is_err()
        );
        let count: i64 = db
            .conn
            .query_row("SELECT count(*) FROM runner_lease_ledger", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn audit_failure_rolls_back_revocation_transition() {
        let f = fixture();
        let mut db = f.store.open(f.org_id).unwrap();
        let (created, _) = db
            .start_runner_lease_at(&f.actor, &f.request, &f.claims, f.now)
            .unwrap();
        let audits = db.verify_audit().unwrap();
        db.conn
            .execute_batch(
                "CREATE TRIGGER reject_runner_lease_revoke_audit BEFORE INSERT ON audit
                 WHEN NEW.action='runner_lease.revoked'
                 BEGIN SELECT RAISE(ABORT,'fixture'); END;",
            )
            .unwrap();
        assert!(
            db.transition_runner_lease_at(
                &f.actor,
                created.lease.lease_id,
                0,
                RunnerLeaseCommand::Revoke,
                f.now + 1,
            )
            .is_err()
        );
        let saved = db
            .runner_lease_at(&f.actor, created.lease.lease_id, f.now + 1)
            .unwrap();
        assert_eq!(saved.lease.state, RunnerLeaseState::Pending);
        assert_eq!(saved.lease.revision, 0);
        assert_eq!(db.verify_audit().unwrap(), audits);
    }

    #[test]
    fn provisional_migration_upgrades_schema_39_store() {
        let (_dir, store, org_id, _token) = crate::tests::fixture();
        let db = store.open(org_id).unwrap();
        db.conn
            .execute_batch(
                "DROP TABLE ui_documents;
             DROP TABLE sandbox_node_bindings;
             DROP TRIGGER remote_artifact_receipt_immutable_delete;
             DROP TRIGGER remote_artifact_receipt_immutable_update;
             DROP TRIGGER remote_artifact_grant_immutable_delete;
             DROP TRIGGER remote_artifact_grant_immutable_update;
             DROP TABLE remote_artifact_receipts;
             DROP INDEX remote_artifact_grants_destination;
             DROP TABLE remote_artifact_grants;
             DROP INDEX approved_node_certificates_state;
             DROP TABLE approved_node_certificates;
             DROP TRIGGER remote_desktop_control_grant_identity_immutable;
             DROP TRIGGER remote_desktop_session_task_immutable;
             DROP INDEX remote_desktop_control_grants_active;
             DROP TABLE remote_desktop_control_grants;
             DROP INDEX remote_desktop_sessions_requester;
             DROP INDEX remote_desktop_sessions_node;
             DROP INDEX remote_desktop_sessions_task;
             DROP TABLE remote_desktop_sessions;
             DROP INDEX remote_desktop_nodes_state;
             DROP TABLE remote_desktop_nodes;
             ALTER TABLE collaboration_messages DROP COLUMN rich_blocks_json;
             DROP TRIGGER runner_lease_immutable_delete;
             DROP TRIGGER runner_lease_state_transition;
             DROP TRIGGER runner_lease_identity_immutable;
             DROP INDEX runner_lease_ledger_attempt_active;
             DROP INDEX runner_lease_ledger_task;
             DROP TABLE runner_lease_ledger;
             DROP TABLE user_profile_access; ALTER TABLE user_access_rules DROP COLUMN max_account_percent; ALTER TABLE user_access_rules DROP COLUMN all_profiles; PRAGMA user_version=49;",
            )
            .unwrap();
        drop(db);

        let reopened = store.open(org_id).unwrap();
        let version: i64 = reopened
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, crate::SCHEMA_VERSION);
        let table_exists: bool = reopened
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='runner_lease_ledger')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(table_exists);
    }
}
