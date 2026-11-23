ALTER TABLE tokens ADD COLUMN id TEXT;
UPDATE tokens SET id=lower(hex(randomblob(16))) WHERE id IS NULL;
CREATE UNIQUE INDEX tokens_id ON tokens(id);
CREATE INDEX tokens_user ON tokens(user_id);
CREATE TABLE login_limits (key TEXT PRIMARY KEY, bucket INTEGER NOT NULL, attempts INTEGER NOT NULL CHECK(attempts>0));
PRAGMA user_version=2;
