-- Keep already recorded messages valid while accepting the parser's smaller 256 KiB input cap.
-- The store validates newly accepted/oversize outcomes against the current parser cap; this
-- compatibility range preserves receipts created by the earlier 1 MiB parser contract.
CREATE TABLE mailbox_rule_receipts_v44 (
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
    rule_revision INTEGER NOT NULL DEFAULT 1 CHECK(typeof(rule_revision)='integer' AND rule_revision BETWEEN 1 AND 2147483647),
    PRIMARY KEY(rule_id,uidvalidity,uid),
    CHECK(task_id IS NULL OR outcome='accepted'),
    CHECK(
        (outcome='accepted' AND reason='none' AND message_size_bytes BETWEEN 1 AND 1048576)
        OR (outcome='ignored' AND reason='none' AND message_size_bytes BETWEEN 0 AND 1048576)
        OR (outcome='rejected' AND reason IN ('malformed_mime','unsupported_message') AND message_size_bytes BETWEEN 0 AND 1048576)
        OR (outcome='rejected' AND reason='oversize_parse' AND message_size_bytes BETWEEN 262145 AND 8388608)
    )
);

INSERT INTO mailbox_rule_receipts_v44(
    rule_id,uidvalidity,uid,body_sha256,message_size_bytes,reason,outcome,message_id,task_id,received_at,rule_revision
)
SELECT
    rule_id,uidvalidity,uid,body_sha256,message_size_bytes,reason,outcome,message_id,task_id,received_at,rule_revision
FROM mailbox_rule_receipts;
DROP TABLE mailbox_rule_receipts;
ALTER TABLE mailbox_rule_receipts_v44 RENAME TO mailbox_rule_receipts;

PRAGMA user_version=44;
