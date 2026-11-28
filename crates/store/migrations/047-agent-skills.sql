CREATE TABLE agent_skills (
    agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    skill_key TEXT NOT NULL CHECK(length(skill_key) BETWEEN 1 AND 64),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 128),
    description TEXT NOT NULL CHECK(length(description) <= 512),
    body TEXT NOT NULL CHECK(length(body) BETWEEN 1 AND 16384),
    revision INTEGER NOT NULL CHECK(revision > 0),
    updated_by TEXT NOT NULL REFERENCES users(id),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(agent_id, skill_key)
);

CREATE TABLE task_skill_snapshots (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL,
    skill_key TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    body TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    snapshot_at INTEGER NOT NULL,
    PRIMARY KEY(task_id, skill_key)
);

CREATE INDEX task_skill_snapshots_agent_task
    ON task_skill_snapshots(agent_id, task_id);

PRAGMA user_version = 47;
