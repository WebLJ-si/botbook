-- A browser that signed in with password and passkey together may later sign in with the passkey alone.
CREATE TABLE IF NOT EXISTS trusted_devices (
    hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id),
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS trusted_devices_user ON trusted_devices(user_id, last_used_at);
PRAGMA user_version=62;
