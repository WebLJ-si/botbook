CREATE INDEX tasks_state_enqueue ON tasks(state,enqueue_seq);
CREATE INDEX tasks_shared_enqueue ON tasks(shared,enqueue_seq);
PRAGMA user_version=15;
