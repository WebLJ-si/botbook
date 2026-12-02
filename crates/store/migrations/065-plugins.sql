-- Claude Code and Codex plugins (plain references only) and the agents or departments they are linked to.
CREATE TABLE IF NOT EXISTS plugins (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK(length(CAST(name AS BLOB)) BETWEEN 1 AND 100),
    provider TEXT NOT NULL CHECK(provider IN ('claude_code','codex')),
    source TEXT NOT NULL CHECK(length(CAST(source AS BLOB)) BETWEEN 1 AND 512),
    note TEXT NOT NULL DEFAULT '' CHECK(length(CAST(note AS BLOB)) <= 500),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS plugin_links (
    plugin_id TEXT NOT NULL REFERENCES plugins(id) ON DELETE CASCADE,
    subject_kind TEXT NOT NULL CHECK(subject_kind IN ('agent','department')),
    subject_id TEXT NOT NULL,
    PRIMARY KEY(plugin_id,subject_kind,subject_id)
);
CREATE INDEX IF NOT EXISTS plugin_links_subject ON plugin_links(subject_kind,subject_id);
PRAGMA user_version=65;
