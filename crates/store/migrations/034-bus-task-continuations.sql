CREATE TABLE task_tool_calls (
    task_id TEXT NOT NULL REFERENCES tasks(id),
    sequence INTEGER NOT NULL CHECK(sequence BETWEEN 0 AND 7),
    call_json TEXT NOT NULL CHECK(length(CAST(call_json AS BLOB))<=262144),
    result_json TEXT CHECK(result_json IS NULL OR length(CAST(result_json AS BLOB))<=2097152),
    created_at INTEGER NOT NULL CHECK(created_at>=0),
    PRIMARY KEY(task_id,sequence)
);
CREATE INDEX task_tool_calls_pending ON task_tool_calls(task_id,sequence) WHERE result_json IS NULL;

CREATE TABLE agent_bus_suspensions (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    request_id TEXT NOT NULL UNIQUE REFERENCES agent_bus_requests(id),
    created_at INTEGER NOT NULL CHECK(created_at>=0)
);
PRAGMA user_version=34;
