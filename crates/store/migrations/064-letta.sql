-- Letta agent-memory servers and the agents or departments allowed to use them.
CREATE TABLE IF NOT EXISTS letta_servers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK(length(CAST(name AS BLOB)) BETWEEN 1 AND 100),
    base_url TEXT NOT NULL CHECK(length(CAST(base_url AS BLOB)) BETWEEN 1 AND 2048),
    api_key_encrypted BLOB,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS letta_links (
    server_id TEXT NOT NULL REFERENCES letta_servers(id) ON DELETE CASCADE,
    subject_kind TEXT NOT NULL CHECK(subject_kind IN ('agent','department')),
    subject_id TEXT NOT NULL,
    access TEXT NOT NULL CHECK(access IN ('read','read_write')),
    PRIMARY KEY(server_id,subject_kind,subject_id)
);
CREATE INDEX IF NOT EXISTS letta_links_subject ON letta_links(subject_kind,subject_id);
PRAGMA user_version=64;
