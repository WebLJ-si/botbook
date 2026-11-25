ALTER TABLE agent_routes RENAME TO agent_routes_v26;
CREATE TABLE agent_routes(
 agent_id TEXT PRIMARY KEY REFERENCES agents(id) ON DELETE CASCADE,
 links_json TEXT NOT NULL CHECK(json_valid(links_json)),
 policy_json TEXT NOT NULL CHECK(json_valid(policy_json)),
 revision INTEGER NOT NULL CHECK(revision>=1),
 updated_by TEXT NOT NULL REFERENCES users(id),
 selection TEXT NOT NULL DEFAULT 'fixed'
 CHECK(selection IN ('fixed','least_used','least_busy','cost_aware'))
);
INSERT INTO agent_routes(agent_id,links_json,policy_json,revision,updated_by,selection)
SELECT agent_id,links_json,policy_json,revision,updated_by,selection FROM agent_routes_v26;
DROP TABLE agent_routes_v26;
CREATE INDEX execution_attempt_agent_measured_started
ON execution_attempts(agent_id,started_at)
WHERE measurement='provider_reported' AND input_tokens IS NOT NULL
 AND cached_input_tokens IS NOT NULL AND output_tokens IS NOT NULL;
PRAGMA user_version=27;
