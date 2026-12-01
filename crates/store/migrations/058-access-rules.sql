CREATE TABLE IF NOT EXISTS agent_account_rules (
    agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    allowed INTEGER NOT NULL CHECK(allowed IN (0,1)),
    weekly_tokens INTEGER CHECK(weekly_tokens IS NULL OR weekly_tokens > 0),
    max_account_percent INTEGER CHECK(max_account_percent IS NULL OR max_account_percent BETWEEN 1 AND 100),
    PRIMARY KEY(agent_id, profile_id)
);
CREATE TABLE IF NOT EXISTS user_access_rules (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    all_agents INTEGER NOT NULL CHECK(all_agents IN (0,1)),
    weekly_tokens INTEGER CHECK(weekly_tokens IS NULL OR weekly_tokens > 0)
);
CREATE TABLE IF NOT EXISTS user_agent_access (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    PRIMARY KEY(user_id, agent_id)
);
CREATE TABLE IF NOT EXISTS account_usage_observations (
    profile_id TEXT PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
    used_percent INTEGER NOT NULL CHECK(used_percent BETWEEN 0 AND 100),
    observed_at INTEGER NOT NULL
);
PRAGMA user_version=58;
