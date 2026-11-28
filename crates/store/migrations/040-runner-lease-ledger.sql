-- Provisional standalone F2 migration (local schema version 40 only).
-- COLLISION WARNING: Migration number 040 collides with F4 (migrations
-- 040-049: schedules, webhooks, mail, etc.) and F5 (migrations 040-*:
-- remote-desktop, channels, etc.). Do NOT apply or stack these branch-local
-- 040+ migration sequences together as-is on a shared database. During final
-- cross-phase integration, renumber this runner-lease-ledger migration after
-- the reconciled F4/F5 migration sequence and update PRAGMA user_version and
-- crates/store/src/lib.rs accordingly.
CREATE TABLE runner_lease_ledger (
    lease_id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL REFERENCES organization(id),
    audience_id TEXT NOT NULL,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    attempt_id TEXT NOT NULL REFERENCES execution_attempts(id),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    idempotency_key TEXT NOT NULL,
    jti TEXT NOT NULL,
    claims_fingerprint TEXT NOT NULL CHECK (
        length(claims_fingerprint)=71
        AND substr(claims_fingerprint,1,7)='sha256:'
        AND substr(claims_fingerprint,8) NOT GLOB '*[^0-9a-f]*'
    ),
    policy_id TEXT NOT NULL CHECK (policy_id='bot_task_v1'),
    issued_at INTEGER NOT NULL CHECK (issued_at>=0),
    expires_at INTEGER NOT NULL CHECK (
        expires_at>issued_at AND expires_at-issued_at<=600
    ),
    state TEXT NOT NULL CHECK (
        state IN ('pending','running','stopped','revoked','expired')
    ),
    revision INTEGER NOT NULL CHECK (revision>=0),
    created_at INTEGER NOT NULL CHECK (created_at>=0),
    updated_at INTEGER NOT NULL CHECK (updated_at>=created_at),
    UNIQUE (organization_id,idempotency_key),
    UNIQUE (organization_id,jti)
);
CREATE INDEX runner_lease_ledger_task ON runner_lease_ledger(task_id,created_at);
CREATE UNIQUE INDEX runner_lease_ledger_attempt_active
ON runner_lease_ledger(attempt_id)
WHERE state IN ('pending','running');

CREATE TRIGGER runner_lease_identity_immutable
BEFORE UPDATE OF lease_id,organization_id,audience_id,task_id,attempt_id,profile_id,
    idempotency_key,jti,claims_fingerprint,policy_id,issued_at,expires_at,created_at
ON runner_lease_ledger
BEGIN
    SELECT RAISE(ABORT,'immutable_runner_lease_identity');
END;

CREATE TRIGGER runner_lease_immutable_delete
BEFORE DELETE ON runner_lease_ledger
BEGIN
    SELECT RAISE(ABORT,'immutable_runner_lease_delete');
END;

CREATE TRIGGER runner_lease_state_transition
BEFORE UPDATE ON runner_lease_ledger
WHEN NOT (
    NEW.revision=OLD.revision+1
    AND NEW.updated_at>=OLD.updated_at
    AND (
        (OLD.state='pending' AND NEW.state IN ('running','stopped','revoked','expired'))
        OR (OLD.state='running' AND NEW.state IN ('stopped','revoked','expired'))
    )
)
BEGIN
    SELECT RAISE(ABORT,'invalid_runner_lease_transition');
END;
PRAGMA user_version=40;
