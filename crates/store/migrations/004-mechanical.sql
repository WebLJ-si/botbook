ALTER TABLE tasks ADD COLUMN execution TEXT NOT NULL DEFAULT '{"kind":"mock"}' CHECK(json_valid(execution));
ALTER TABLE tasks ADD COLUMN error_key TEXT;
PRAGMA user_version=4;
