-- Sessions are numbered per agent; a number is never reused.
ALTER TABLE sessions ADD COLUMN number INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;
UPDATE sessions SET number=(SELECT COUNT(*) FROM sessions older WHERE older.agent_id=sessions.agent_id AND older.rowid<=sessions.rowid);
-- Existing sessions start their retention period at the upgrade.
UPDATE sessions SET created_at=CAST(strftime('%s','now') AS INTEGER);
CREATE TABLE IF NOT EXISTS session_numbers (agent_id TEXT PRIMARY KEY REFERENCES agents(id) ON DELETE CASCADE, last INTEGER NOT NULL);
INSERT OR IGNORE INTO session_numbers(agent_id,last) SELECT agent_id,MAX(number) FROM sessions GROUP BY agent_id;
