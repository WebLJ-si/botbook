CREATE TABLE agent_bus_requests (
    id TEXT PRIMARY KEY,
    sender_task_id TEXT NOT NULL REFERENCES tasks(id),
    sender_agent_id TEXT NOT NULL REFERENCES agents(id),
    recipient_agent_id TEXT NOT NULL REFERENCES agents(id),
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    idempotency_key TEXT NOT NULL,
    request_json TEXT NOT NULL CHECK(length(request_json) <= 16384),
    response_json TEXT CHECK(response_json IS NULL OR length(response_json) <= 16384),
    state TEXT NOT NULL CHECK(state IN ('awaiting_approval','queued','delivering','completed','failed','expired')),
    delivery_attempts INTEGER NOT NULL DEFAULT 0 CHECK(delivery_attempts >= 0),
    deadline_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(sender_task_id,idempotency_key)
);
CREATE INDEX agent_bus_requests_task_state ON agent_bus_requests(task_id,state);
CREATE INDEX agent_bus_requests_pending_deadline ON agent_bus_requests(deadline_at)
    WHERE state IN ('awaiting_approval','queued','delivering');
CREATE TRIGGER agent_bus_request_identity_immutable
BEFORE UPDATE OF id,sender_task_id,sender_agent_id,recipient_agent_id,room_id,task_id,idempotency_key,request_json,deadline_at,created_at
ON agent_bus_requests
BEGIN SELECT RAISE(ABORT,'immutable_agent_bus_request'); END;
CREATE TRIGGER agent_bus_request_response_immutable
BEFORE UPDATE OF response_json ON agent_bus_requests
WHEN OLD.response_json IS NOT NULL AND NEW.response_json IS NOT OLD.response_json
BEGIN SELECT RAISE(ABORT,'immutable_agent_bus_response'); END;
CREATE TRIGGER agent_bus_request_immutable_delete
BEFORE DELETE ON agent_bus_requests
BEGIN SELECT RAISE(ABORT,'immutable_agent_bus_request'); END;
PRAGMA user_version=31;
