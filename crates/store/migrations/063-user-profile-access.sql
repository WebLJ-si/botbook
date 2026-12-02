-- A person can be limited to some AI accounts and to a share of an account's provider-reported use.
ALTER TABLE user_access_rules ADD COLUMN all_profiles INTEGER NOT NULL DEFAULT 1 CHECK(all_profiles IN (0,1));
ALTER TABLE user_access_rules ADD COLUMN max_account_percent INTEGER CHECK(max_account_percent IS NULL OR max_account_percent BETWEEN 1 AND 100);
CREATE TABLE IF NOT EXISTS user_profile_access (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    PRIMARY KEY(user_id, profile_id)
);
PRAGMA user_version=63;
