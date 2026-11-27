ALTER TABLE collaboration_messages ADD COLUMN rich_blocks_json TEXT NOT NULL DEFAULT '[]'
    CHECK(length(CAST(rich_blocks_json AS BLOB))<=8192);
PRAGMA user_version=40;
