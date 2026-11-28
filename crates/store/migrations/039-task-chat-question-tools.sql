CREATE TABLE task_chat_questions (
    question_id TEXT PRIMARY KEY REFERENCES collaboration_chat_questions(id),
    task_id TEXT NOT NULL REFERENCES tasks(id),
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    call_sequence INTEGER NOT NULL CHECK(call_sequence BETWEEN 0 AND 7),
    created_at INTEGER NOT NULL CHECK(created_at>=0),
    UNIQUE(task_id,call_sequence),
    UNIQUE(task_id,question_id)
);
CREATE INDEX task_chat_questions_task ON task_chat_questions(task_id,created_at);
CREATE TRIGGER task_chat_question_provenance_immutable_update
BEFORE UPDATE ON task_chat_questions
BEGIN SELECT RAISE(ABORT,'immutable_task_chat_question_provenance'); END;
CREATE TRIGGER task_chat_question_provenance_immutable_delete
BEFORE DELETE ON task_chat_questions
BEGIN SELECT RAISE(ABORT,'immutable_task_chat_question_provenance'); END;

CREATE TABLE task_chat_question_suspensions (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    question_id TEXT NOT NULL UNIQUE REFERENCES task_chat_questions(question_id),
    created_at INTEGER NOT NULL CHECK(created_at>=0)
);
CREATE INDEX task_chat_question_suspensions_question
    ON task_chat_question_suspensions(question_id);
PRAGMA user_version=39;
