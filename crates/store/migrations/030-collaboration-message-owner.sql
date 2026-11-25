CREATE TABLE collaboration_message_owners (
    message_id TEXT PRIMARY KEY REFERENCES collaboration_messages(id),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    root_message_id TEXT NOT NULL REFERENCES collaboration_messages(id),
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    assigned_at INTEGER NOT NULL
);
CREATE TRIGGER collaboration_message_owner_immutable_update
BEFORE UPDATE ON collaboration_message_owners
BEGIN SELECT RAISE(ABORT,'immutable_collaboration_message_owner'); END;
CREATE TRIGGER collaboration_message_owner_immutable_delete
BEFORE DELETE ON collaboration_message_owners
BEGIN SELECT RAISE(ABORT,'immutable_collaboration_message_owner'); END;

INSERT INTO collaboration_message_owners(message_id,task_id,agent_id,root_message_id,room_id,assigned_at)
SELECT message_id,task_id,agent_id,root_message_id,room_id,created_at
FROM (
    SELECT message_id,task_id,agent_id,root_message_id,room_id,created_at,
           ROW_NUMBER() OVER (PARTITION BY message_id ORDER BY created_at,agent_id,task_id) AS owner_rank
    FROM collaboration_dispatch
)
WHERE owner_rank=1;

UPDATE tasks
SET state='failed',error_key='collaboration_owner_superseded'
WHERE state IN ('queued','awaiting_approval')
  AND id IN (
      SELECT d.task_id
      FROM collaboration_dispatch d
      JOIN collaboration_message_owners o ON o.message_id=d.message_id
      WHERE d.task_id<>o.task_id
  );

INSERT INTO events(task_id,kind,data)
SELECT id,'failed','collaboration_owner_superseded'
FROM tasks
WHERE error_key='collaboration_owner_superseded';

PRAGMA user_version=30;
