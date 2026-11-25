ALTER TABLE tasks
ADD COLUMN is_deferrable INTEGER NOT NULL DEFAULT 0 CHECK(is_deferrable IN (0,1));
PRAGMA user_version=24;
