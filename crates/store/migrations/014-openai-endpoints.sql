-- The configuration is private to the current human owner of its profile.
CREATE TABLE profile_endpoints (
    profile_id TEXT PRIMARY KEY REFERENCES profiles(id),
    owner_user_id TEXT NOT NULL REFERENCES users(id),
    origin TEXT NOT NULL CHECK(length(CAST(origin AS BLOB)) BETWEEN 1 AND 2048),
    model TEXT NOT NULL CHECK(length(CAST(model AS BLOB)) BETWEEN 1 AND 200),
    source TEXT NOT NULL CHECK(source IN ('local','api_key')),
    api_key_encrypted BLOB,
    api_key_opt_in INTEGER NOT NULL DEFAULT 0 CHECK(api_key_opt_in IN (0,1)),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    revision INTEGER NOT NULL CHECK(revision>=1),
    CHECK(enabled=0 OR source='local' OR (api_key_opt_in=1 AND api_key_encrypted IS NOT NULL))
);
-- No table has an inbound foreign key to execution_attempts. Keep foreign_keys enabled.
-- Preserve the AUTOINCREMENT high-water mark, including deleted historical attempts.
CREATE TABLE execution_attempt_sequence_v14 (value INTEGER NOT NULL);
INSERT INTO execution_attempt_sequence_v14(value)
SELECT COALESCE((SELECT seq FROM sqlite_sequence WHERE name='execution_attempts'),0);
CREATE TABLE execution_attempts_v14 (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    driver_kind TEXT NOT NULL CHECK(driver_kind IN ('mock','mechanical','claude_cli','codex_cli','openai_endpoint')),
    state TEXT NOT NULL CHECK(state IN ('running','completed','failed','deferred','interrupted')),
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    measurement TEXT NOT NULL CHECK(measurement IN ('not_applicable','unavailable','provider_reported')),
    input_tokens INTEGER,
    cached_input_tokens INTEGER,
    output_tokens INTEGER,
    CHECK((state='running' AND finished_at IS NULL) OR (state<>'running' AND finished_at IS NOT NULL)),
    CHECK((measurement='provider_reported' AND input_tokens>=0 AND cached_input_tokens>=0
       AND cached_input_tokens<=input_tokens AND output_tokens>=0
       AND input_tokens IS NOT NULL AND cached_input_tokens IS NOT NULL AND output_tokens IS NOT NULL)
       OR (measurement<>'provider_reported' AND input_tokens IS NULL AND cached_input_tokens IS NULL AND output_tokens IS NULL))
);
INSERT INTO execution_attempts_v14 SELECT * FROM execution_attempts;
DROP TABLE execution_attempts;
ALTER TABLE execution_attempts_v14 RENAME TO execution_attempts;
UPDATE sqlite_sequence SET seq=MAX(seq,(SELECT value FROM execution_attempt_sequence_v14))
WHERE name='execution_attempts';
INSERT INTO sqlite_sequence(name,seq)
SELECT 'execution_attempts',value FROM execution_attempt_sequence_v14
WHERE NOT EXISTS(SELECT 1 FROM sqlite_sequence WHERE name='execution_attempts');
DROP TABLE execution_attempt_sequence_v14;
CREATE UNIQUE INDEX execution_attempt_active ON execution_attempts(task_id) WHERE state='running';
CREATE INDEX execution_attempt_profile ON execution_attempts(profile_id,sequence);
CREATE INDEX execution_attempt_agent ON execution_attempts(agent_id,sequence);
CREATE TRIGGER execution_attempt_identity_immutable BEFORE UPDATE OF id,task_id,agent_id,profile_id,driver_kind,started_at ON execution_attempts
BEGIN SELECT RAISE(ABORT,'immutable_execution_attempt'); END;
CREATE TRIGGER execution_attempt_measurement_immutable BEFORE UPDATE OF measurement,input_tokens,cached_input_tokens,output_tokens ON execution_attempts
WHEN OLD.measurement='provider_reported'
BEGIN SELECT RAISE(ABORT,'immutable_execution_measurement'); END;
CREATE TRIGGER execution_attempt_terminal_immutable BEFORE UPDATE ON execution_attempts
WHEN OLD.state<>'running'
BEGIN SELECT RAISE(ABORT,'immutable_execution_attempt_terminal'); END;
PRAGMA user_version=14;
