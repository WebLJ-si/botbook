ALTER TABLE proactive_collaboration_policy ADD COLUMN authorization_token_id TEXT REFERENCES tokens(id);
ALTER TABLE proactive_collaboration_policy ADD COLUMN max_tasks_per_hour INTEGER NOT NULL DEFAULT 16 CHECK(max_tasks_per_hour BETWEEN 1 AND 128);
ALTER TABLE proactive_collaboration_policy ADD COLUMN last_proactive_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE proactive_collaboration_policy ADD COLUMN allow_unknown_subscription_quota INTEGER NOT NULL DEFAULT 0 CHECK(allow_unknown_subscription_quota IN (0,1));
ALTER TABLE collaboration_messages ADD COLUMN authorization_token_id TEXT REFERENCES tokens(id);
CREATE TABLE agent_collaboration_grants (
    agent_id TEXT PRIMARY KEY REFERENCES agents(id),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    owner_user_id TEXT NOT NULL REFERENCES users(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1))
);
CREATE TABLE collaboration_dispatch (
    message_id TEXT NOT NULL REFERENCES collaboration_messages(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    root_message_id TEXT NOT NULL REFERENCES collaboration_messages(id),
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    quota_remaining_percent INTEGER CHECK(quota_remaining_percent IS NULL OR quota_remaining_percent BETWEEN 0 AND 100),
    context TEXT NOT NULL CHECK(json_valid(context)),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(message_id,agent_id)
);
CREATE INDEX collaboration_dispatch_root ON collaboration_dispatch(root_message_id);
CREATE INDEX collaboration_dispatch_budget ON collaboration_dispatch(created_at);
CREATE INDEX collaboration_dispatch_agent ON collaboration_dispatch(agent_id,created_at);
CREATE TRIGGER collaboration_dispatch_context_immutable BEFORE UPDATE ON collaboration_dispatch
BEGIN SELECT RAISE(ABORT,'immutable_collaboration_dispatch'); END;
PRAGMA user_version=11;
