ALTER TABLE tasks ADD COLUMN wake_reason TEXT NOT NULL DEFAULT ''
 CHECK(wake_reason IN ('','utc_hour_window'));
PRAGMA user_version=28;
