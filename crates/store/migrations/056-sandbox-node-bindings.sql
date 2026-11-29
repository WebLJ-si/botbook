CREATE TABLE IF NOT EXISTS sandbox_node_bindings (
    target_kind TEXT NOT NULL CHECK(target_kind IN ('agent', 'department')),
    target_id TEXT NOT NULL,
    node_id TEXT NOT NULL REFERENCES remote_desktop_nodes(id) ON DELETE CASCADE,
    PRIMARY KEY(target_kind, target_id)
);
CREATE INDEX IF NOT EXISTS sandbox_node_bindings_node_idx ON sandbox_node_bindings(node_id);
PRAGMA user_version=56;
