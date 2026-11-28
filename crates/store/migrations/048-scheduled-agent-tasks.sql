CREATE TABLE scheduled_agent_tasks (
    id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    created_by TEXT NOT NULL REFERENCES users(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    prompt TEXT NOT NULL CHECK(length(CAST(prompt AS BLOB)) BETWEEN 1 AND 32768),
    interval_seconds INTEGER NOT NULL CHECK(interval_seconds BETWEEN 60 AND 2592000),
    max_runs_per_hour INTEGER NOT NULL DEFAULT 1 CHECK(max_runs_per_hour BETWEEN 1 AND 8),
    allow_unknown_budget INTEGER NOT NULL DEFAULT 0 CHECK(allow_unknown_budget IN (0,1)),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    next_run_at INTEGER NOT NULL CHECK(next_run_at>=0),
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    created_at INTEGER NOT NULL CHECK(created_at>=0)
);
CREATE INDEX scheduled_agent_tasks_due ON scheduled_agent_tasks(enabled,next_run_at,id);
CREATE TABLE scheduled_agent_occurrences (
    schedule_id TEXT NOT NULL REFERENCES scheduled_agent_tasks(id),
    schedule_revision INTEGER NOT NULL CHECK(schedule_revision>=0),
    scheduled_for INTEGER NOT NULL CHECK(scheduled_for>=0),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    trigger_message_id TEXT NOT NULL UNIQUE REFERENCES collaboration_messages(id),
    created_at INTEGER NOT NULL CHECK(created_at>=0),
    PRIMARY KEY(schedule_id,scheduled_for)
);
CREATE INDEX scheduled_agent_occurrences_hourly ON scheduled_agent_occurrences(schedule_id,created_at);
CREATE INDEX collaboration_messages_task_created
    ON collaboration_messages(task_id,created_at DESC,sequence DESC);
CREATE INDEX execution_attempt_task_state ON execution_attempts(task_id,state);
PRAGMA user_version=48;
