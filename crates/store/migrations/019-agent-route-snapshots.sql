CREATE TABLE agent_routes(
 agent_id TEXT PRIMARY KEY REFERENCES agents(id) ON DELETE CASCADE,
 links_json TEXT NOT NULL CHECK(json_valid(links_json)),
 policy_json TEXT NOT NULL CHECK(json_valid(policy_json)),
 revision INTEGER NOT NULL CHECK(revision>=1),
 updated_by TEXT NOT NULL REFERENCES users(id)
);
ALTER TABLE tasks ADD COLUMN route_snapshot TEXT NOT NULL DEFAULT '{"links":[],"policy":{"availability":"only_available","api_key_opt_in":null},"revision":0}' CHECK(json_valid(route_snapshot));
ALTER TABLE tasks ADD COLUMN route_index INTEGER NOT NULL DEFAULT 0 CHECK(route_index>=0);
CREATE TRIGGER task_route_snapshot_immutable BEFORE UPDATE OF route_snapshot ON tasks
WHEN OLD.route_snapshot<>NEW.route_snapshot
BEGIN SELECT RAISE(ABORT,'immutable_task_route_snapshot'); END;
PRAGMA user_version=19;
