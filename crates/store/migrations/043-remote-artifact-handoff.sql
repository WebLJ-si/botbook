CREATE TABLE remote_artifact_grants (
    transfer_id TEXT PRIMARY KEY CHECK(length(transfer_id)=36),
    source_node_id TEXT NOT NULL CHECK(length(source_node_id)=36),
    source_task_id TEXT NOT NULL CHECK(length(source_task_id)=36),
    destination_node_id TEXT NOT NULL CHECK(length(destination_node_id)=36),
    destination_task_id TEXT NOT NULL REFERENCES tasks(id),
    destination_agent_id TEXT NOT NULL REFERENCES agents(id),
    destination_created_by TEXT NOT NULL REFERENCES users(id),
    destination_token_id TEXT NOT NULL REFERENCES tokens(id),
    sha256 TEXT NOT NULL CHECK(length(sha256)=64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    size_bytes INTEGER NOT NULL CHECK(size_bytes BETWEEN 0 AND 1048435),
    source_pin_revision INTEGER NOT NULL CHECK(source_pin_revision>0),
    destination_pin_revision INTEGER NOT NULL CHECK(destination_pin_revision>0),
    granted_by TEXT NOT NULL REFERENCES users(id),
    created_at INTEGER NOT NULL CHECK(created_at>0),
    CHECK(source_node_id<>destination_node_id),
    UNIQUE(transfer_id,sha256,size_bytes)
);
CREATE INDEX remote_artifact_grants_destination ON remote_artifact_grants(destination_task_id,sha256);
CREATE TABLE remote_artifact_receipts (
    transfer_id TEXT PRIMARY KEY,
    sha256 TEXT NOT NULL CHECK(length(sha256)=64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    size_bytes INTEGER NOT NULL CHECK(size_bytes BETWEEN 0 AND 1048435),
    received_by TEXT NOT NULL REFERENCES users(id),
    received_at INTEGER NOT NULL CHECK(received_at>0),
    FOREIGN KEY(transfer_id,sha256,size_bytes)
        REFERENCES remote_artifact_grants(transfer_id,sha256,size_bytes)
);
CREATE TRIGGER remote_artifact_grant_immutable_update BEFORE UPDATE ON remote_artifact_grants
BEGIN SELECT RAISE(ABORT,'immutable_remote_artifact_grant'); END;
CREATE TRIGGER remote_artifact_grant_immutable_delete BEFORE DELETE ON remote_artifact_grants
BEGIN SELECT RAISE(ABORT,'immutable_remote_artifact_grant'); END;
CREATE TRIGGER remote_artifact_receipt_immutable_update BEFORE UPDATE ON remote_artifact_receipts
BEGIN SELECT RAISE(ABORT,'immutable_remote_artifact_receipt'); END;
CREATE TRIGGER remote_artifact_receipt_immutable_delete BEFORE DELETE ON remote_artifact_receipts
BEGIN SELECT RAISE(ABORT,'immutable_remote_artifact_receipt'); END;
PRAGMA user_version=43;
