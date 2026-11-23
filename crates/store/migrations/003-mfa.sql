CREATE TABLE user_mfa (
  user_id TEXT PRIMARY KEY REFERENCES users(id),
  pending_secret BLOB,
  pending_expires_at INTEGER,
  active_secret BLOB,
  last_step INTEGER NOT NULL DEFAULT -1
);
CREATE TABLE recovery_codes (user_id TEXT NOT NULL REFERENCES users(id), hash TEXT NOT NULL, PRIMARY KEY(user_id,hash));
PRAGMA user_version=3;
