CREATE TABLE organization_charter (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    purpose TEXT NOT NULL DEFAULT '' CHECK(length(CAST(purpose AS BLOB))<=2048),
    instructions TEXT NOT NULL DEFAULT '' CHECK(length(CAST(instructions AS BLOB))<=8192),
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0)
);
INSERT INTO organization_charter(singleton) VALUES(1);
CREATE TABLE agent_descriptions (
    agent_id TEXT PRIMARY KEY REFERENCES agents(id),
    description TEXT NOT NULL CHECK(length(CAST(description AS BLOB))<=1024),
    revision INTEGER NOT NULL CHECK(revision>=1)
);
CREATE TABLE collaboration_rooms (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK(length(CAST(name AS BLOB)) BETWEEN 1 AND 200),
    kind TEXT NOT NULL CHECK(kind IN ('organization','group')),
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0)
);
CREATE UNIQUE INDEX one_organization_room ON collaboration_rooms(kind) WHERE kind='organization';
INSERT INTO collaboration_rooms(id,name,kind) VALUES(
    lower(hex(randomblob(4)))||'-'||lower(hex(randomblob(2)))||'-'||lower(hex(randomblob(2)))||'-'||lower(hex(randomblob(2)))||'-'||lower(hex(randomblob(6))),
    'organization','organization'
);
CREATE TABLE collaboration_room_members (
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    PRIMARY KEY(room_id,agent_id)
);
CREATE TRIGGER collaboration_explicit_group_only BEFORE INSERT ON collaboration_room_members
WHEN (SELECT kind FROM collaboration_rooms WHERE id=NEW.room_id)!='group'
BEGIN SELECT RAISE(ABORT,'implicit_organization_membership'); END;
CREATE TABLE collaboration_messages (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    room_id TEXT NOT NULL REFERENCES collaboration_rooms(id),
    author_kind TEXT NOT NULL CHECK(author_kind IN ('human','agent')),
    author_key TEXT NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id),
    agent_id TEXT REFERENCES agents(id),
    task_id TEXT REFERENCES tasks(id),
    idempotency_key TEXT NOT NULL CHECK(length(CAST(idempotency_key AS BLOB)) BETWEEN 1 AND 128),
    content TEXT NOT NULL CHECK(length(CAST(content AS BLOB)) BETWEEN 1 AND 32768),
    root_message_id TEXT NOT NULL REFERENCES collaboration_messages(id),
    reply_to TEXT REFERENCES collaboration_messages(id),
    hop INTEGER NOT NULL CHECK(hop BETWEEN 0 AND 8),
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    CHECK((author_kind='human' AND agent_id IS NULL AND task_id IS NULL) OR (author_kind='agent' AND agent_id IS NOT NULL AND task_id IS NOT NULL)),
    CHECK((reply_to IS NULL AND hop=0 AND root_message_id=id) OR (reply_to IS NOT NULL AND hop>0)),
    UNIQUE(room_id,author_kind,author_key,idempotency_key)
);
CREATE INDEX collaboration_history ON collaboration_messages(room_id,sequence DESC);
CREATE TABLE proactive_collaboration_policy (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    interval_seconds INTEGER NOT NULL DEFAULT 900 CHECK(interval_seconds BETWEEN 60 AND 86400),
    min_budget_percent INTEGER NOT NULL DEFAULT 25 CHECK(min_budget_percent BETWEEN 5 AND 100),
    max_turns INTEGER NOT NULL DEFAULT 2 CHECK(max_turns BETWEEN 1 AND 8),
    cooldown_seconds INTEGER NOT NULL DEFAULT 300 CHECK(cooldown_seconds BETWEEN 30 AND 86400),
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0)
);
INSERT INTO proactive_collaboration_policy(singleton) VALUES(1);
CREATE TABLE organization_node_binding (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    organization_id TEXT NOT NULL UNIQUE REFERENCES organization(id),
    node_id TEXT NOT NULL,
    label TEXT NOT NULL CHECK(length(CAST(label AS BLOB)) BETWEEN 1 AND 200)
);
CREATE TRIGGER organization_node_binding_immutable BEFORE UPDATE ON organization_node_binding
BEGIN SELECT RAISE(ABORT,'immutable_node_binding'); END;
CREATE TRIGGER organization_node_binding_no_delete BEFORE DELETE ON organization_node_binding
BEGIN SELECT RAISE(ABORT,'immutable_node_binding'); END;
CREATE TABLE cross_organization_bridges (
    id TEXT PRIMARY KEY,
    destination_organization_id TEXT NOT NULL,
    destination_node_id TEXT NOT NULL,
    capabilities TEXT NOT NULL CHECK(json_valid(capabilities)),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    approved_by TEXT REFERENCES users(id),
    approved_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    CHECK(enabled=0 OR (approved_by IS NOT NULL AND approved_at IS NOT NULL)),
    UNIQUE(destination_organization_id,destination_node_id)
);
ALTER TABLE tasks ADD COLUMN organization_context TEXT CHECK(organization_context IS NULL OR json_valid(organization_context));
CREATE TRIGGER task_organization_context_immutable BEFORE UPDATE OF organization_context ON tasks
WHEN OLD.organization_context IS NOT NULL AND OLD.organization_context IS NOT NEW.organization_context
BEGIN SELECT RAISE(ABORT,'immutable_organization_context'); END;
PRAGMA user_version=10;
