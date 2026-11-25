CREATE TABLE user_preferences(
 user_id TEXT PRIMARY KEY REFERENCES users(id),
 preferred_language TEXT NOT NULL CHECK(preferred_language IN('auto','sl','en')),
 response_detail TEXT NOT NULL CHECK(response_detail IN('auto','brief','balanced','detailed')),
 revision INTEGER NOT NULL CHECK(revision>=1)
);
PRAGMA user_version=18;
