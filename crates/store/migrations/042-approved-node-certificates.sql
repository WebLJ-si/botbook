CREATE TABLE approved_node_certificates (
    node_id TEXT PRIMARY KEY CHECK(length(node_id)=36),
    sha256_fingerprint TEXT NOT NULL CHECK(length(sha256_fingerprint)=64 AND sha256_fingerprint NOT GLOB '*[^0-9a-f]*'),
    state TEXT NOT NULL CHECK(state IN ('approved','revoked')),
    revision INTEGER NOT NULL CHECK(revision>0),
    updated_by TEXT NOT NULL REFERENCES users(id),
    updated_at INTEGER NOT NULL CHECK(updated_at>0),
    revoked_by TEXT REFERENCES users(id),
    revoked_at INTEGER,
    CHECK((state='approved' AND revoked_by IS NULL AND revoked_at IS NULL) OR
          (state='revoked' AND revoked_by IS NOT NULL AND revoked_at IS NOT NULL))
);
CREATE INDEX approved_node_certificates_state ON approved_node_certificates(state,node_id);
PRAGMA user_version=42;
