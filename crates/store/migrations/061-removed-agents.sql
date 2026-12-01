-- A removed agent keeps its tasks and audit trail but can no longer be chosen or given work.
CREATE TABLE IF NOT EXISTS removed_agents (
    agent_id TEXT PRIMARY KEY REFERENCES agents(id),
    removed_at INTEGER NOT NULL,
    removed_by TEXT NOT NULL
);
PRAGMA user_version=61;
