CREATE TABLE lead_delegation_permissions(
 lead_agent_id TEXT PRIMARY KEY REFERENCES agents(id) ON DELETE RESTRICT,
 allow_create INTEGER NOT NULL CHECK(allow_create IN(0,1)),
 allow_remove INTEGER NOT NULL CHECK(allow_remove IN(0,1)),
 allow_call INTEGER NOT NULL CHECK(allow_call IN(0,1)),
 max_children INTEGER NOT NULL CHECK(max_children BETWEEN 0 AND 8),
 revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
 updated_by TEXT NOT NULL REFERENCES users(id),
 authorization_token_id TEXT NOT NULL REFERENCES tokens(id)
);
CREATE TABLE lead_delegation_children(
 lead_agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE RESTRICT,
 child_agent_id TEXT NOT NULL UNIQUE REFERENCES agents(id) ON DELETE RESTRICT,
 created_by_task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE RESTRICT,
 active INTEGER NOT NULL DEFAULT 1 CHECK(active IN(0,1)),
 created_at INTEGER NOT NULL,
 removed_at INTEGER,
 PRIMARY KEY(lead_agent_id,child_agent_id)
);
CREATE INDEX lead_delegation_children_active ON lead_delegation_children(lead_agent_id,active);
PRAGMA user_version=38;
