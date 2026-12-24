ALTER TABLE scheduled_agent_tasks ADD COLUMN proactive_level TEXT
    CHECK(proactive_level IS NULL OR proactive_level IN ('low','medium','high'));
CREATE UNIQUE INDEX IF NOT EXISTS scheduled_agent_tasks_proactive
    ON scheduled_agent_tasks(agent_id) WHERE proactive_level IS NOT NULL;
PRAGMA user_version=66;
