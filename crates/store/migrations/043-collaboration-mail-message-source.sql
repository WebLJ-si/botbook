CREATE TABLE collaboration_mail_message_sources (
    message_id TEXT PRIMARY KEY REFERENCES collaboration_messages(id),
    rule_id TEXT NOT NULL REFERENCES mailbox_rules(id),
    configured_by TEXT NOT NULL REFERENCES users(id),
    created_at INTEGER NOT NULL
);
CREATE TRIGGER collaboration_mail_source_must_match_message
BEFORE INSERT ON collaboration_mail_message_sources
WHEN NOT EXISTS (
    SELECT 1 FROM collaboration_messages m
    WHERE m.id=NEW.message_id
      AND m.author_kind='human'
      AND m.author_key='mail:'||NEW.rule_id
      AND m.user_id=NEW.configured_by
      AND m.agent_id IS NULL
      AND m.task_id IS NULL
)
BEGIN SELECT RAISE(ABORT,'mail_source_message_mismatch'); END;
CREATE TRIGGER collaboration_mail_source_identity_immutable
BEFORE UPDATE ON collaboration_mail_message_sources
BEGIN SELECT RAISE(ABORT,'immutable_mail_message_source'); END;
CREATE TRIGGER collaboration_mail_source_no_delete
BEFORE DELETE ON collaboration_mail_message_sources
BEGIN SELECT RAISE(ABORT,'immutable_mail_message_source'); END;
PRAGMA user_version=43;
