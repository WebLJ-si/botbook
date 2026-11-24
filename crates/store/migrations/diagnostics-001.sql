CREATE TABLE metadata(node_id TEXT NOT NULL);
CREATE TABLE diagnostics(
 sequence INTEGER PRIMARY KEY AUTOINCREMENT,
 id TEXT NOT NULL,
 node_id TEXT NOT NULL,
 received_at INTEGER NOT NULL,
 remote INTEGER NOT NULL CHECK(remote IN(0,1)),
 severity TEXT NOT NULL CHECK(severity IN('info','warning','error')),
 payload TEXT NOT NULL CHECK(length(CAST(payload AS BLOB))<=2048),
 UNIQUE(node_id,id)
);
CREATE INDEX diagnostics_received ON diagnostics(received_at);
CREATE INDEX diagnostics_local ON diagnostics(remote,sequence);
CREATE INDEX diagnostics_node ON diagnostics(node_id,sequence);
CREATE INDEX diagnostics_severity ON diagnostics(severity,sequence);
PRAGMA user_version=1;
