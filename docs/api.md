# Development API

All tenant routes require `Authorization: Bearer <token>` and operate on the database for `{org}`. Tokens are hashed at rest, organization-bound, expire after 30 days and carry read/write/admin scope. The role is independently checked. Password login issues one-hour sessions; persistent login budgets allow five attempts per account per five-minute bucket and thirty per organization per minute. Two concurrent login hashes are allowed per process. MFA is pending; use only on loopback for development.

| Method | Path | Policy |
|---|---|---|
| GET | `/health` | Bearer token + X-Organization-ID header; non-guest read; reports mock/non-production |
| GET | `/v1/orgs/{org}/openapi.json` | Authenticated, non-guest read |
| POST | `/v1/orgs/{org}/tasks` | Member/admin/owner with write scope; sharing requires admin |
| GET | `/v1/orgs/{org}/tasks/{task}` | Reader/member/admin/owner, or guest for a shared task |
| POST | `/v1/orgs/{org}/tasks/{task}/approve` | Admin/owner with admin scope |
| GET | `/v1/orgs/{org}/tasks/{task}/events` | Same visibility as task; SSE with persistent sequence IDs |

POST tasks requires an `Idempotency-Key` header (1–200 bytes) and JSON `{"input":"hello","approval":false,"shared":false}`. Approval defaults to true, sharing to false. Input is limited to 32 KiB; request bodies to 40 KiB. Reusing a key with different content is a conflict. All writes append audit rows in the same SQLite transaction; audit records deliberately contain identifiers/actions, not prompts or secrets.

SSE sends queued/running/answer/completed events (or awaiting_approval). Pass `Last-Event-ID` to replay later events. Authorization is checked every polling batch. The current mock produces one answer event, not token-level provider streaming. Streams close on completion or lost authorization.

Use `serverctl openapi` for generated schema without starting the server. Error responses from application handlers use stable i18n keys in `{"error":"forbidden"}`; `i18n/sl.json` and `i18n/en.json` map the keys. Framework-level malformed request errors are not yet normalized into that catalog.

## Storage and administration

`DATA_DIR/organization.json` identifies the primary organization; `DATA_DIR/organizations/<uuid>/store.sqlite` contains its WAL database. Setup creates the owner, a mock profile, and a lead agent. Direct untrusted strings are never used as directory components. The daemon takes an exclusive file lock before recovering running tasks and verifies the audit before serving.

`serverctl add-user <name> <role> <scope>` reads the administrator token and the new password on successive stdin lines and prints a new token. It cannot create another owner. `serverctl backup` creates a uniquely named SQLite backup below DATA_DIR through the online backup API and runs integrity_check. Backup can run while the daemon writes.

Hash chaining detects modified rows, missing interior rows and invalid sequence/hash links. It does not detect a fully rewritten chain or tail truncation without an external trusted checkpoint; external anchoring is NOT implemented. Audit verify does not provide a signature or proof against a privileged database administrator.

## Identity API

- `POST /v1/orgs/{org}/auth/login`: JSON username/password; authenticates credentials, derives maximum scope from the current role, and returns `{token,info}` with a one-hour expiry. Passwords are never accepted as command arguments. Unknown account and invalid password return the same 401; an existing Argon2 hash is verified for unknown accounts too. Expensive hashing runs outside SQLite write transactions and the async executor. Persistent account/org budgets return 429 and survive restart.
- `GET /v1/orgs/{org}/tokens`: list the caller's token metadata only (up to 100), without raw tokens or hashes.
- `POST /v1/orgs/{org}/tokens`: JSON scope/lifetime_seconds (60–2592000). Caller role and token scope independently cap delegation. Expiry cannot exceed the parent token's expiry.
- `POST /v1/orgs/{org}/tokens/rotate`: replaces the caller's token, preserving scope and expiry, and atomically revokes the old one.
- `DELETE /v1/orgs/{org}/tokens/{id}`: revoke one's own token; revoking another user's token requires admin role and scope.
- `POST /v1/orgs/{org}/auth/logout`: revoke the presented token.

Token delivery is the sole intentional credential output from authentication operations and has `Cache-Control: no-store`. Errors never include submitted credential values. The Secret wrapper redacts Debug/Display and zeroizes its owned buffer on drop; this is not a claim that transport buffers or all temporary third-party allocations are erased.

Migration 002 assigns identifiers to existing hashed tokens without invalidating their credentials. A migration test verifies a version-one database remains usable. Token issue/revoke/rotate and login results are audited transactionally. Self-service token operations are available to readers/guests for their own identity, while data-write policy remains unchanged.
