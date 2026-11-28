-- Bounded task-first lookup of immutable historical attempt measurements.
CREATE INDEX execution_attempt_task_sequence
ON execution_attempts(task_id,sequence DESC);
PRAGMA user_version=46;
