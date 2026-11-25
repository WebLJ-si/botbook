CREATE TABLE task_result_schemas (
    id TEXT PRIMARY KEY CHECK(length(id)=36),
    collection TEXT NOT NULL UNIQUE CHECK(length(collection) BETWEEN 1 AND 64),
    definition_json TEXT NOT NULL CHECK(length(definition_json)<=16384),
    revision INTEGER NOT NULL CHECK(revision>0),
    created_by TEXT NOT NULL REFERENCES users(id),
    updated_at INTEGER NOT NULL CHECK(updated_at>=0)
);
CREATE TABLE task_result_submissions (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    schema_id TEXT NOT NULL REFERENCES task_result_schemas(id),
    natural_key TEXT NOT NULL CHECK(length(natural_key) BETWEEN 1 AND 256),
    value_json TEXT NOT NULL CHECK(length(value_json)<=65536),
    document_revision INTEGER NOT NULL CHECK(document_revision>0),
    created_at INTEGER NOT NULL CHECK(created_at>=0)
);
CREATE INDEX task_result_submissions_schema ON task_result_submissions(schema_id,created_at,task_id);
CREATE TABLE result_collection_documents (
    schema_id TEXT NOT NULL REFERENCES task_result_schemas(id),
    natural_key TEXT NOT NULL CHECK(length(natural_key) BETWEEN 1 AND 256),
    task_id TEXT NOT NULL REFERENCES tasks(id),
    value_json TEXT NOT NULL CHECK(length(value_json)<=65536),
    revision INTEGER NOT NULL CHECK(revision>0),
    updated_at INTEGER NOT NULL CHECK(updated_at>=0),
    PRIMARY KEY(schema_id,natural_key)
);
CREATE INDEX result_collection_documents_task ON result_collection_documents(task_id);
PRAGMA user_version=33;
