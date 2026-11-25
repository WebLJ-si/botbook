CREATE TABLE token_budget_policies(
    scope_kind TEXT NOT NULL CHECK(scope_kind IN ('organization','agent')),
    scope_id TEXT NOT NULL,
    limit_tokens INTEGER CHECK(limit_tokens IS NULL OR limit_tokens > 0),
    revision INTEGER NOT NULL CHECK(revision >= 1),
    updated_by TEXT NOT NULL REFERENCES users(id),
    PRIMARY KEY(scope_kind, scope_id),
    CHECK((scope_kind='organization' AND scope_id='organization') OR
          (scope_kind='agent' AND scope_id<>'organization'))
);
PRAGMA user_version=20;
