CREATE TABLE agent_result_schema_assignments (
    agent_id TEXT PRIMARY KEY REFERENCES agents(id) ON DELETE RESTRICT,
    revision INTEGER NOT NULL CHECK(revision>0),
    updated_by TEXT NOT NULL REFERENCES users(id),
    updated_at INTEGER NOT NULL CHECK(updated_at>=0)
);
CREATE TABLE agent_result_schema_links (
    agent_id TEXT NOT NULL REFERENCES agent_result_schema_assignments(agent_id) ON DELETE CASCADE,
    schema_id TEXT NOT NULL REFERENCES task_result_schemas(id) ON DELETE RESTRICT,
    PRIMARY KEY(agent_id,schema_id)
);
CREATE INDEX agent_result_schema_links_schema ON agent_result_schema_links(schema_id,agent_id);
PRAGMA user_version=36;
