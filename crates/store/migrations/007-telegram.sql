CREATE TABLE telegram_channels (
  id TEXT PRIMARY KEY,name TEXT NOT NULL UNIQUE,enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
  session_id TEXT NOT NULL REFERENCES sessions(id),chat_id INTEGER NOT NULL CHECK(chat_id<>0),allowed_users TEXT NOT NULL CHECK(json_valid(allowed_users)),
  service_user_id TEXT NOT NULL REFERENCES users(id),service_token_id TEXT NOT NULL REFERENCES tokens(id),
  bot_token BLOB NOT NULL,bot_token_hash TEXT NOT NULL UNIQUE,require_approval INTEGER NOT NULL DEFAULT 1 CHECK(require_approval IN (0,1)),
  next_offset INTEGER NOT NULL DEFAULT 0 CHECK(next_offset>=0),last_error TEXT
);
PRAGMA user_version=7;
