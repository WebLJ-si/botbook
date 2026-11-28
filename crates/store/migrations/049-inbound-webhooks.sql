CREATE TABLE inbound_webhooks(
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    owner_user_id TEXT NOT NULL REFERENCES users(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    secret_ciphertext BLOB NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>=1),
    created_at INTEGER NOT NULL CHECK(created_at>=0)
);
CREATE TABLE inbound_webhook_events(
    webhook_id TEXT NOT NULL REFERENCES inbound_webhooks(id),
    event_digest TEXT NOT NULL CHECK(length(event_digest)=64),
    body_digest TEXT NOT NULL CHECK(length(body_digest)=64),
    message_id TEXT NOT NULL REFERENCES collaboration_messages(id),
    task_id TEXT NOT NULL REFERENCES tasks(id),
    accepted_at INTEGER NOT NULL CHECK(accepted_at>=0),
    PRIMARY KEY(webhook_id,event_digest),
    UNIQUE(message_id),
    UNIQUE(task_id)
);
CREATE INDEX inbound_webhook_events_rate
    ON inbound_webhook_events(webhook_id,accepted_at);
CREATE TABLE inbound_webhook_tasks(
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    webhook_id TEXT NOT NULL REFERENCES inbound_webhooks(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    webhook_revision INTEGER NOT NULL CHECK(webhook_revision>=1)
);
PRAGMA user_version=49;
