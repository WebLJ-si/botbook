ALTER TABLE telegram_channels ADD COLUMN last_update_at INTEGER NOT NULL DEFAULT 0;
CREATE TABLE telegram_inbox (channel_id TEXT NOT NULL REFERENCES telegram_channels(id),update_id INTEGER NOT NULL CHECK(update_id>=0),task_id TEXT NOT NULL REFERENCES tasks(id),PRIMARY KEY(channel_id,update_id),UNIQUE(channel_id,task_id));
CREATE TABLE telegram_deliveries (id TEXT PRIMARY KEY,channel_id TEXT NOT NULL REFERENCES telegram_channels(id),task_id TEXT NOT NULL REFERENCES tasks(id),part INTEGER NOT NULL CHECK(part>=0),text TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','inflight','sent','uncertain')),remote_message_id INTEGER CHECK(remote_message_id IS NULL OR remote_message_id>0),error_key TEXT,UNIQUE(channel_id,task_id,part));
CREATE INDEX telegram_delivery_state ON telegram_deliveries(channel_id,state);
PRAGMA user_version=8;
