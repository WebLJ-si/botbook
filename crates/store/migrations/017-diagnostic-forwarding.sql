CREATE TABLE diagnostic_grants(
 id TEXT PRIMARY KEY,
 token_hash TEXT NOT NULL UNIQUE,
 source_node_id TEXT NOT NULL,
 source_organization_id TEXT NOT NULL,
 owner_user_id TEXT NOT NULL REFERENCES users(id),
 expires_at INTEGER NOT NULL,
 revoked INTEGER NOT NULL DEFAULT 0 CHECK(revoked IN(0,1)),
 window_started INTEGER NOT NULL DEFAULT 0,
 batches_in_window INTEGER NOT NULL DEFAULT 0,
 last_received_at INTEGER
);
CREATE TABLE diagnostic_target(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 origin TEXT NOT NULL,
 collector_node_id TEXT NOT NULL,
 credential BLOB NOT NULL,
 ca_pem TEXT,
 enabled INTEGER NOT NULL CHECK(enabled IN(0,1)),
 owner_user_id TEXT NOT NULL REFERENCES users(id),
 revision INTEGER NOT NULL CHECK(revision>0),
 acknowledged_sequence INTEGER NOT NULL DEFAULT 0 CHECK(acknowledged_sequence>=0)
);
PRAGMA user_version=17;
