CREATE TABLE remote_desktop_nodes (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL CHECK(length(CAST(label AS BLOB)) BETWEEN 1 AND 128),
    state TEXT NOT NULL CHECK(state IN ('approved','revoked')),
    approved_by TEXT NOT NULL REFERENCES users(id),
    approved_at INTEGER NOT NULL CHECK(approved_at>0),
    revoked_by TEXT REFERENCES users(id),
    revoked_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    CHECK((state='approved' AND revoked_by IS NULL AND revoked_at IS NULL) OR
          (state='revoked' AND revoked_by IS NOT NULL AND revoked_at IS NOT NULL))
);
CREATE INDEX remote_desktop_nodes_state ON remote_desktop_nodes(state,id);

CREATE TABLE remote_desktop_sessions (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE RESTRICT,
    node_id TEXT NOT NULL REFERENCES remote_desktop_nodes(id) ON DELETE RESTRICT,
    requester_user_id TEXT NOT NULL REFERENCES users(id),
    state TEXT NOT NULL CHECK(state IN ('pending','approved','revoked')),
    requested_at INTEGER NOT NULL CHECK(requested_at>0),
    expires_at INTEGER NOT NULL CHECK(expires_at>requested_at),
    approved_by TEXT REFERENCES users(id),
    approved_at INTEGER,
    revoked_by TEXT REFERENCES users(id),
    revoked_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    CHECK((state='pending' AND approved_by IS NULL AND approved_at IS NULL AND revoked_by IS NULL AND revoked_at IS NULL) OR
          (state='approved' AND approved_by IS NOT NULL AND approved_at IS NOT NULL AND revoked_by IS NULL AND revoked_at IS NULL) OR
          (state='revoked' AND revoked_by IS NOT NULL AND revoked_at IS NOT NULL)),
    UNIQUE(id,task_id)
);
CREATE INDEX remote_desktop_sessions_requester ON remote_desktop_sessions(requester_user_id,requested_at DESC,id);
CREATE INDEX remote_desktop_sessions_node ON remote_desktop_sessions(node_id,state,expires_at);
CREATE INDEX remote_desktop_sessions_task ON remote_desktop_sessions(task_id,requested_at DESC,id);

CREATE TABLE remote_desktop_control_grants (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    granted_by TEXT NOT NULL REFERENCES users(id),
    granted_at INTEGER NOT NULL CHECK(granted_at>0),
    expires_at INTEGER NOT NULL CHECK(expires_at>granted_at),
    revoked_by TEXT REFERENCES users(id),
    revoked_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>=1),
    CHECK((revoked_by IS NULL AND revoked_at IS NULL) OR
          (revoked_by IS NOT NULL AND revoked_at IS NOT NULL)),
    FOREIGN KEY(session_id,task_id) REFERENCES remote_desktop_sessions(id,task_id) ON DELETE RESTRICT
);
CREATE INDEX remote_desktop_control_grants_active ON remote_desktop_control_grants(session_id,task_id,expires_at DESC);

CREATE TRIGGER remote_desktop_session_task_immutable
BEFORE UPDATE OF task_id ON remote_desktop_sessions
WHEN NEW.task_id<>OLD.task_id
BEGIN SELECT RAISE(ABORT,'remote-desktop task binding is immutable'); END;

CREATE TRIGGER remote_desktop_control_grant_identity_immutable
BEFORE UPDATE OF session_id,task_id,granted_by,granted_at ON remote_desktop_control_grants
WHEN NEW.session_id<>OLD.session_id OR NEW.task_id<>OLD.task_id OR NEW.granted_by<>OLD.granted_by OR NEW.granted_at<>OLD.granted_at
BEGIN SELECT RAISE(ABORT,'remote-desktop grant identity is immutable'); END;

PRAGMA user_version=41;
