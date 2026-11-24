-- Each queue claim is an attempt, not proof that a billable model request occurred.
CREATE TABLE execution_attempts (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    driver_kind TEXT NOT NULL CHECK(driver_kind IN ('mock','mechanical','claude_cli','codex_cli')),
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
PRAGMA user_version=13;
