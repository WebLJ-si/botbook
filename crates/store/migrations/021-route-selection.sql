ALTER TABLE agent_routes
ADD COLUMN selection TEXT NOT NULL DEFAULT 'fixed'
CHECK(selection IN ('fixed','least_used'));
CREATE INDEX execution_attempt_profile_started
ON execution_attempts(profile_id, started_at);
ALTER TABLE tasks
ADD COLUMN route_selection_applied INTEGER NOT NULL DEFAULT 0
CHECK(route_selection_applied IN (0,1));
PRAGMA user_version=21;
