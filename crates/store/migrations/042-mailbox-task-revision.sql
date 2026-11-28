-- Bind delivered tasks to the exact mailbox rule revision that authorized them.
ALTER TABLE mailbox_rule_receipts
ADD COLUMN rule_revision INTEGER NOT NULL DEFAULT 1
CHECK(typeof(rule_revision)='integer' AND rule_revision BETWEEN 1 AND 2147483647);
PRAGMA user_version=42;
