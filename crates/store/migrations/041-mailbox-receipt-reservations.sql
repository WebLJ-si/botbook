-- Provisional follow-on to mailbox schema 040. One durable hash-only in-flight UID per rule.
CREATE TABLE mailbox_rule_receipt_reservations (
    rule_id TEXT PRIMARY KEY REFERENCES mailbox_rules(id) ON DELETE CASCADE,
    uidvalidity INTEGER NOT NULL CHECK(typeof(uidvalidity)='integer' AND uidvalidity BETWEEN 1 AND 4294967295),
    uid INTEGER NOT NULL CHECK(typeof(uid)='integer' AND uid BETWEEN 1 AND 4294967295),
    body_sha256 BLOB NOT NULL CHECK(typeof(body_sha256)='blob' AND length(body_sha256)=32),
    message_size_bytes INTEGER NOT NULL CHECK(typeof(message_size_bytes)='integer' AND message_size_bytes BETWEEN 0 AND 8388608),
    expected_revision INTEGER NOT NULL CHECK(typeof(expected_revision)='integer' AND expected_revision BETWEEN 1 AND 2147483647),
    expected_uidvalidity INTEGER CHECK(expected_uidvalidity IS NULL OR (typeof(expected_uidvalidity)='integer' AND expected_uidvalidity BETWEEN 1 AND 4294967295)),
    expected_cursor_uid INTEGER NOT NULL CHECK(typeof(expected_cursor_uid)='integer' AND expected_cursor_uid BETWEEN 0 AND 4294967295),
    reserved_at INTEGER NOT NULL CHECK(reserved_at>=0),
    UNIQUE(rule_id,uidvalidity,uid),
    CHECK(expected_uidvalidity IS NOT uidvalidity OR expected_cursor_uid < uid)
);
PRAGMA user_version=41;
