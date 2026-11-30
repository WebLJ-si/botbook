-- UI configuration belongs to the same transactional backup and audit boundary as agents.
CREATE TABLE ui_documents (
    key TEXT PRIMARY KEY,
    document TEXT NOT NULL CHECK(json_valid(document))
);
PRAGMA user_version=57;
