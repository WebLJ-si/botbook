CREATE TABLE organization_departments (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK(length(CAST(name AS BLOB)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK(length(CAST(description AS BLOB))<=1024),
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    created_by TEXT NOT NULL REFERENCES users(id),
    idempotency_key TEXT NOT NULL UNIQUE CHECK(length(CAST(idempotency_key AS BLOB)) BETWEEN 1 AND 128),
    request_hash TEXT NOT NULL CHECK(length(request_hash)=64)
);
CREATE TABLE organization_department_members (
    department_id TEXT NOT NULL REFERENCES organization_departments(id) ON DELETE RESTRICT,
    agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE RESTRICT,
    PRIMARY KEY(department_id,agent_id)
);
CREATE INDEX organization_department_members_agent ON organization_department_members(agent_id,department_id);
PRAGMA user_version=35;
