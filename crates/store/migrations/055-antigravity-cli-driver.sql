-- Allow Antigravity CLI (agy) profiles as an explicit sandboxed driver kind.
CREATE TABLE execution_attempt_sequence_v55 (value INTEGER NOT NULL);
INSERT INTO execution_attempt_sequence_v55(value)
SELECT COALESCE((SELECT seq FROM sqlite_sequence WHERE name='execution_attempts'),0);
CREATE TABLE execution_attempts_v55 (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    driver_kind TEXT NOT NULL CHECK(driver_kind IN ('mock','mechanical','claude_cli','codex_cli','antigravity_cli','openai_endpoint','acp')),
    state TEXT NOT NULL CHECK(state IN ('running','completed','failed','deferred','interrupted')),
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    measurement TEXT NOT NULL CHECK(measurement IN ('not_applicable','unavailable','provider_reported')),
    input_tokens INTEGER,
    cached_input_tokens INTEGER,
    output_tokens INTEGER,
    pricing_revision INTEGER CHECK(pricing_revision IS NULL OR pricing_revision > 0),
    input_eur_micros_per_million INTEGER CHECK(input_eur_micros_per_million IS NULL OR input_eur_micros_per_million BETWEEN 0 AND 1000000000000),
    cached_input_eur_micros_per_million INTEGER CHECK(cached_input_eur_micros_per_million IS NULL OR cached_input_eur_micros_per_million BETWEEN 0 AND 1000000000000),
    output_eur_micros_per_million INTEGER CHECK(output_eur_micros_per_million IS NULL OR output_eur_micros_per_million BETWEEN 0 AND 1000000000000),
    cost_eur TEXT,
    CHECK((state='running' AND finished_at IS NULL) OR (state<>'running' AND finished_at IS NOT NULL)),
    CHECK((measurement='provider_reported' AND input_tokens>=0 AND cached_input_tokens>=0
       AND cached_input_tokens<=input_tokens AND output_tokens>=0
       AND input_tokens IS NOT NULL AND cached_input_tokens IS NOT NULL AND output_tokens IS NOT NULL)
       OR (measurement<>'provider_reported' AND input_tokens IS NULL AND cached_input_tokens IS NULL AND output_tokens IS NULL))
);
INSERT INTO execution_attempts_v55(
    sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,
    measurement,input_tokens,cached_input_tokens,output_tokens,
    pricing_revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,
    output_eur_micros_per_million,cost_eur
)
SELECT
    sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,
    measurement,input_tokens,cached_input_tokens,output_tokens,
    pricing_revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,
    output_eur_micros_per_million,cost_eur
FROM execution_attempts;
DROP TABLE execution_attempts;
ALTER TABLE execution_attempts_v55 RENAME TO execution_attempts;
UPDATE sqlite_sequence SET seq=MAX(seq,(SELECT value FROM execution_attempt_sequence_v55))
WHERE name='execution_attempts';
INSERT INTO sqlite_sequence(name,seq)
SELECT 'execution_attempts',value FROM execution_attempt_sequence_v55
WHERE NOT EXISTS(SELECT 1 FROM sqlite_sequence WHERE name='execution_attempts');
DROP TABLE execution_attempt_sequence_v55;

CREATE UNIQUE INDEX execution_attempt_active ON execution_attempts(task_id) WHERE state='running';
CREATE INDEX execution_attempt_profile ON execution_attempts(profile_id,sequence);
CREATE INDEX execution_attempt_agent ON execution_attempts(agent_id,sequence);
CREATE INDEX execution_attempt_profile_started ON execution_attempts(profile_id,started_at);
CREATE INDEX execution_attempt_profile_active ON execution_attempts(profile_id) WHERE state='running';
CREATE INDEX execution_attempt_agent_measured_started
ON execution_attempts(agent_id,started_at)
WHERE measurement='provider_reported' AND input_tokens IS NOT NULL
 AND cached_input_tokens IS NOT NULL AND output_tokens IS NOT NULL;
CREATE INDEX execution_attempt_task_sequence ON execution_attempts(task_id,sequence DESC);
CREATE INDEX execution_attempt_task_state ON execution_attempts(task_id,state);

CREATE TRIGGER execution_attempt_identity_immutable BEFORE UPDATE OF id,task_id,agent_id,profile_id,driver_kind,started_at ON execution_attempts
BEGIN SELECT RAISE(ABORT,'immutable_execution_attempt'); END;
CREATE TRIGGER execution_attempt_measurement_immutable BEFORE UPDATE OF measurement,input_tokens,cached_input_tokens,output_tokens ON execution_attempts
WHEN OLD.measurement='provider_reported'
BEGIN SELECT RAISE(ABORT,'immutable_execution_measurement'); END;
CREATE TRIGGER execution_attempt_terminal_immutable BEFORE UPDATE ON execution_attempts
WHEN OLD.state<>'running'
BEGIN SELECT RAISE(ABORT,'immutable_execution_attempt_terminal'); END;
CREATE TRIGGER execution_attempt_pricing_immutable BEFORE UPDATE OF pricing_revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million ON execution_attempts
BEGIN SELECT RAISE(ABORT,'immutable_execution_pricing'); END;
CREATE TRIGGER execution_attempt_priced_cost_immutable BEFORE UPDATE OF cost_eur ON execution_attempts
WHEN OLD.measurement='provider_reported'
BEGIN SELECT RAISE(ABORT,'immutable_execution_cost'); END;

PRAGMA user_version=55;
