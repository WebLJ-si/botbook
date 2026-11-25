CREATE TABLE artifact_task_transfers (
    sha256 TEXT NOT NULL CHECK(length(sha256)=64),
    size_bytes INTEGER NOT NULL CHECK(size_bytes>=0 AND size_bytes<=33554432),
    sender_task_id TEXT NOT NULL REFERENCES tasks(id),
    sender_agent_id TEXT NOT NULL REFERENCES agents(id),
    recipient_task_id TEXT NOT NULL REFERENCES tasks(id),
    recipient_agent_id TEXT NOT NULL REFERENCES agents(id),
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    granted_by TEXT NOT NULL REFERENCES users(id),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(sha256,recipient_task_id),
    UNIQUE(sender_task_id,recipient_task_id,sha256)
);
CREATE INDEX artifact_task_transfers_recipient ON artifact_task_transfers(recipient_task_id,sha256);
CREATE TRIGGER artifact_task_transfer_immutable_update
BEFORE UPDATE ON artifact_task_transfers
BEGIN SELECT RAISE(ABORT,'immutable_artifact_task_transfer'); END;
CREATE TRIGGER artifact_task_transfer_immutable_delete
BEFORE DELETE ON artifact_task_transfers
BEGIN SELECT RAISE(ABORT,'immutable_artifact_task_transfer'); END;
PRAGMA user_version=32;
