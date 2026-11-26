CREATE TABLE collaboration_chat_questions (
    id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    message_id TEXT NOT NULL UNIQUE REFERENCES collaboration_messages(id),
    created_by TEXT NOT NULL REFERENCES users(id),
    idempotency_key TEXT NOT NULL CHECK(length(CAST(idempotency_key AS BLOB)) BETWEEN 1 AND 128),
    request_hash TEXT NOT NULL CHECK(length(request_hash)=64),
    prompt TEXT NOT NULL CHECK(length(CAST(prompt AS BLOB)) BETWEEN 1 AND 4096),
    kind TEXT NOT NULL CHECK(kind IN ('boolean','choice')),
    choices_json TEXT NOT NULL CHECK(json_valid(choices_json) AND json_type(choices_json)='array'),
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL CHECK(expires_at>created_at),
    answered_at INTEGER,
    answer_json TEXT CHECK(answer_json IS NULL OR json_valid(answer_json)),
    answered_by TEXT REFERENCES users(id),
    answer_idempotency_key TEXT CHECK(answer_idempotency_key IS NULL OR length(CAST(answer_idempotency_key AS BLOB)) BETWEEN 1 AND 128),
    answer_hash TEXT CHECK(answer_hash IS NULL OR length(answer_hash)=64),
    CHECK((kind='boolean' AND json_array_length(choices_json)=0)
       OR (kind='choice' AND json_array_length(choices_json) BETWEEN 2 AND 8)),
    CHECK((answered_at IS NULL AND answer_json IS NULL AND answered_by IS NULL
           AND answer_idempotency_key IS NULL AND answer_hash IS NULL)
       OR (answered_at IS NOT NULL AND answer_json IS NOT NULL AND answered_by IS NOT NULL
           AND answer_idempotency_key IS NOT NULL AND answer_hash IS NOT NULL)),
    UNIQUE(room_id,created_by,idempotency_key)
);
CREATE INDEX collaboration_chat_questions_room_message
    ON collaboration_chat_questions(room_id,message_id);
CREATE INDEX collaboration_chat_questions_expiry
    ON collaboration_chat_questions(expires_at) WHERE answered_at IS NULL;
CREATE TRIGGER collaboration_chat_question_definition_immutable
BEFORE UPDATE OF id,room_id,message_id,created_by,idempotency_key,request_hash,prompt,kind,choices_json,created_at,expires_at
ON collaboration_chat_questions
BEGIN SELECT RAISE(ABORT,'immutable_chat_question'); END;
CREATE TRIGGER collaboration_chat_question_answer_immutable
BEFORE UPDATE OF answered_at,answer_json,answered_by,answer_idempotency_key,answer_hash
ON collaboration_chat_questions
WHEN OLD.answered_at IS NOT NULL
BEGIN SELECT RAISE(ABORT,'immutable_chat_question_answer'); END;
PRAGMA user_version=37;
