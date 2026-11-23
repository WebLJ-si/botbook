ALTER TABLE profiles ADD COLUMN name TEXT NOT NULL DEFAULT '';
UPDATE profiles SET name=CASE WHEN kind='mock' THEN 'default-mock' ELSE kind||'-'||substr(id,1,8) END;
CREATE UNIQUE INDEX profiles_name ON profiles(name);
CREATE UNIQUE INDEX agents_name ON agents(name);
ALTER TABLE tasks ADD COLUMN agent_id TEXT REFERENCES agents(id);
ALTER TABLE tasks ADD COLUMN profile_id TEXT REFERENCES profiles(id);
UPDATE tasks SET agent_id=(SELECT id FROM agents WHERE name='lead' LIMIT 1);
UPDATE tasks SET profile_id=(SELECT profile_id FROM agents WHERE id=tasks.agent_id);
PRAGMA user_version=5;
