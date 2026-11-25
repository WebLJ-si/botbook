ALTER TABLE agent_routes RENAME TO agent_routes_v22;
CREATE TABLE agent_routes(
 agent_id TEXT PRIMARY KEY REFERENCES agents(id) ON DELETE CASCADE,
 links_json TEXT NOT NULL CHECK(json_valid(links_json)),
 policy_json TEXT NOT NULL CHECK(json_valid(policy_json)),
 revision INTEGER NOT NULL CHECK(revision>=1),
 updated_by TEXT NOT NULL REFERENCES users(id),
 selection TEXT NOT NULL DEFAULT 'fixed'
 CHECK(selection IN ('fixed','least_used','least_busy'))
);
INSERT INTO agent_routes(agent_id,links_json,policy_json,revision,updated_by,selection)
SELECT agent_id,links_json,policy_json,revision,updated_by,selection FROM agent_routes_v22;
DROP TABLE agent_routes_v22;
CREATE INDEX execution_attempt_profile_active
ON execution_attempts(profile_id) WHERE state='running';
ALTER TABLE tasks
ADD COLUMN least_busy_deferrals INTEGER NOT NULL DEFAULT 0
CHECK(least_busy_deferrals>=0);
PRAGMA user_version=23;
