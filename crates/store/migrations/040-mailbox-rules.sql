-- Configuration and durable IMAP cursor/dedup metadata only. No poller is enabled by this migration.
CREATE TABLE mailbox_rules (
    id TEXT PRIMARY KEY,
    host TEXT NOT NULL CHECK(length(host) BETWEEN 1 AND 253),
    port INTEGER NOT NULL CHECK(port IN (143,993)),
    transport TEXT NOT NULL CHECK(transport IN ('start_tls','implicit_tls')),
    mailbox TEXT NOT NULL CHECK(length(mailbox) BETWEEN 1 AND 255),
    username TEXT NOT NULL CHECK(length(username) BETWEEN 1 AND 254),
    credential_ciphertext BLOB CHECK(credential_ciphertext IS NULL OR length(credential_ciphertext) BETWEEN 41 AND 1024),
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    created_by TEXT NOT NULL REFERENCES users(id),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    uidvalidity INTEGER CHECK(uidvalidity IS NULL OR (typeof(uidvalidity)='integer' AND uidvalidity BETWEEN 1 AND 4294967295)),
    last_uid INTEGER NOT NULL DEFAULT 0 CHECK(typeof(last_uid)='integer' AND last_uid BETWEEN 0 AND 4294967295),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(typeof(revision)='integer' AND revision BETWEEN 1 AND 2147483647),
    created_at INTEGER NOT NULL CHECK(created_at>=0),
    updated_at INTEGER NOT NULL CHECK(updated_at>=0),
    CHECK((uidvalidity IS NULL AND last_uid=0) OR uidvalidity IS NOT NULL),
    CHECK((transport='start_tls' AND port=143) OR (transport='implicit_tls' AND port=993))
);
CREATE INDEX mailbox_rules_room ON mailbox_rules(room_id,created_at,id);
CREATE UNIQUE INDEX mailbox_rules_source ON mailbox_rules(host,port,mailbox,username);

-- Preserve every UIDVALIDITY namespace ever explicitly bound so resets cannot silently reuse one.
CREATE TABLE mailbox_rule_uidvalidity_history (
    rule_id TEXT NOT NULL REFERENCES mailbox_rules(id) ON DELETE CASCADE,
    uidvalidity INTEGER NOT NULL CHECK(typeof(uidvalidity)='integer' AND uidvalidity BETWEEN 1 AND 4294967295),
    created_by TEXT NOT NULL REFERENCES users(id),
    reason TEXT NOT NULL CHECK(reason IN ('initial_seed','admin_reset','worker_first_use')),
    created_at INTEGER NOT NULL CHECK(created_at>=0),
    PRIMARY KEY(rule_id,uidvalidity)
);
CREATE INDEX mailbox_rule_uidvalidity_history_rule ON mailbox_rule_uidvalidity_history(rule_id,created_at);

-- Receipt rows contain only bounded identifiers, complete raw-message digests, and parser outcomes.
CREATE TABLE mailbox_rule_receipts (
    rule_id TEXT NOT NULL REFERENCES mailbox_rules(id) ON DELETE CASCADE,
    uidvalidity INTEGER NOT NULL CHECK(typeof(uidvalidity)='integer' AND uidvalidity BETWEEN 1 AND 4294967295),
    uid INTEGER NOT NULL CHECK(typeof(uid)='integer' AND uid BETWEEN 1 AND 4294967295),
    body_sha256 BLOB NOT NULL CHECK(typeof(body_sha256)='blob' AND length(body_sha256)=32),
    message_size_bytes INTEGER NOT NULL DEFAULT 0 CHECK(typeof(message_size_bytes)='integer' AND message_size_bytes BETWEEN 0 AND 8388608),
    reason TEXT NOT NULL DEFAULT 'none' CHECK(reason IN ('none','malformed_mime','unsupported_message','oversize_parse')),
    outcome TEXT NOT NULL CHECK(outcome IN ('accepted','ignored','rejected')),
    message_id TEXT REFERENCES collaboration_messages(id),
    task_id TEXT REFERENCES tasks(id),
    received_at INTEGER NOT NULL CHECK(received_at>=0),
    PRIMARY KEY(rule_id,uidvalidity,uid),
    CHECK(task_id IS NULL OR outcome='accepted'),
    CHECK(
        (outcome='accepted' AND reason='none' AND message_size_bytes BETWEEN 1 AND 1048576)
        OR (outcome='ignored' AND reason='none' AND message_size_bytes BETWEEN 0 AND 1048576)
        OR (outcome='rejected' AND reason IN ('malformed_mime','unsupported_message') AND message_size_bytes BETWEEN 0 AND 1048576)
        OR (outcome='rejected' AND reason='oversize_parse' AND message_size_bytes BETWEEN 1048577 AND 8388608)
    )
);
PRAGMA user_version=40;
