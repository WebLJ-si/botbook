# Development API

All tenant routes require `Authorization: Bearer <token>` and operate on the database for `{org}`. Tokens are hashed at rest, organization-bound, expire after 30 days and carry read/write/admin scope. The role is independently checked. Password login issues one-hour sessions; persistent login budgets allow five attempts per account per five-minute bucket and thirty per organization per minute. Two concurrent login hashes are allowed per process. TOTP MFA is available; remote exposure remains disabled.

| Method | Path | Policy |
|---|---|---|
| GET | `/health` | Bearer token + X-Organization-ID header; non-guest read; reports mock/non-production |
| GET | `/v1/orgs/{org}/openapi.json` | Authenticated, non-guest read |
| POST | `/v1/orgs/{org}/tasks` | Member/admin/owner with write scope; sharing requires admin |
| GET | `/v1/orgs/{org}/tasks/{task}` | Reader/member/admin/owner, or guest for a shared task |
| POST | `/v1/orgs/{org}/tasks/{task}/approve` | Admin/owner with admin scope |
| GET | `/v1/orgs/{org}/tasks/{task}/events` | Same visibility as task; SSE with persistent sequence IDs |
| GET | `/v1/orgs/{org}/inefficiency` | Admin-only, bounded, observe-only signal report |

POST tasks requires an `Idempotency-Key` header (1–200 bytes) and JSON `{"input":"hello","approval":false,"shared":false}`. Approval defaults to true, sharing and `deferrable` default to false. A deferrable task uses least-busy route selection for that task, waiting with a durable retry if every eligible profile is active. Input is limited to 32 KiB; request bodies to 40 KiB. Reusing a key with different content or deferrable setting is a conflict. All writes append audit rows in the same SQLite transaction; audit records deliberately contain identifiers/actions, not prompts or secrets.

SSE sends queued/running/answer/completed events (or awaiting_approval). A collaboration sender waiting for its one bus request emits a durable `waiting` event with data `agent_bus_response`; after the response, failure, expiry or revocation becomes terminal, the same task emits `queued` with data `agent_bus_response_ready` and resumes. A collaboration owner task using `ask_question` emits `waiting` with data `collaboration_question`; an authenticated answer atomically wakes that same task and emits `queued` with data `collaboration_question_answered`. Expired questions are woken by the durable queue claim path with data `collaboration_question_expired`. Task GET and list projections report `waiting_bus` or `waiting_question` while their durable suspension exists; these filters exclude the task from `queued`. The internal task row remains queued behind durable suspension markers so it cannot be claimed early. When a task resumes at its configured UTC hour-window opening, it emits one durable `route_window_opened` event before `running`, with fixed data `utc_hour_window`; reconnect with `Last-Event-ID` to replay it. Generic availability retries do not emit this event. Authorization is checked every polling batch. The current mock produces one answer event, not token-level provider streaming. Streams close on completion or lost authorization.

Use `serverctl openapi` for generated schema without starting the server. Error responses from application handlers use stable i18n keys in `{"error":"forbidden"}`; `i18n/sl.json` and `i18n/en.json` map the keys. Framework-level malformed request errors are not yet normalized into that catalog.

## Collaboration chat questions

Room question routes require an authenticated bearer token and current room visibility; writes require current write scope and role. `GET /v1/orgs/{org}/collaboration/rooms/{room}/questions?before=&limit=` returns a chronological page. `POST` to the same path accepts `{prompt,kind,choices,ttl_seconds}` and an `Idempotency-Key`; `kind` is `boolean` (with an empty choices list) or `choice` (2–8 labels). Prompts are limited to 4 KiB, labels to 64 bytes, and expiry to 30 seconds–24 hours. `POST /v1/orgs/{org}/collaboration/questions/{question}/answer` accepts an `answer` tagged as `{kind:"boolean",value:true|false}` or `{kind:"choice",index:0}` and also requires an idempotency key. The first answer is immutable; a matching retry returns it, while a different answer/key conflicts. Question text and choice labels are untrusted display data. Collaboration owner tasks can create the same bounded question through the fixed `ask_question` tool; the server binds it to its current task and room provenance. A valid answer or expiry wakes and resumes the same task; resumed tool history contains a terminal `QuestionFinished` observation. See [collaboration limits](collaboration.md).

## Mailbox rule metadata (contract only)

Admin-only `POST /v1/orgs/{org}/mail/rules` stores one mailbox/room/agent metadata binding with a write-only credential. TLS mode is fixed to STARTTLS/143 or implicit TLS/993. Every rule starts disabled; `GET /mail/rules`, `GET /mail/rules/{rule}`, and revisioned `POST /mail/rules/{rule}/disable` expose status without username or credential. `POST /mail/rules/{rule}/credential/rotate` accepts `{expected_revision,credential}`, replaces the encrypted value under the next revision AAD, and leaves the rule disabled. This rotates a single credential under the current application key; it does not rekey `vault.key`. Disable clears the active encrypted credential row; an administrator may later explicitly configure a new secret by rotation, still disabled. A disabled rule's cursor can be reseeded through `POST /mail/rules/{rule}/cursor/reset`; the body must include expected revision, nullable expected UIDVALIDITY, expected UID, exact source host/port/mailbox/username confirmation, and the new UIDVALIDITY/UID. Old UIDVALIDITY epochs are recorded and cannot be reused. The organization is limited to 16 rules; host, mailbox, username and credential lengths are bounded; hosts must be multi-label DNS names, not IP literals. The store checks current organization room/agent membership and audit authorization. **This is still not IMAP intake:** activation is only metadata state; there is no IMAP connection/poller, MIME dispatch path, message-to-task delivery transaction, or SMTP. The store has a non-API, short-lived worker snapshot and an atomic parsed-mail-to-task dispatch boundary; mail provenance is persisted separately from human author messages. No daemon consumer exists yet, and the API never polls. WAL/backups may retain prior ciphertext; rotation and disable are logical application revocation, not secure historical erasure. A SQLite-only backup contains this ciphertext but not `vault.key`, so restore requires the original application key. Before enabling a production poller, the operator must choose the supported auth mechanism, system-vs-operator CA policy, outbound DNS/private-IP/proxy policy, initial UID/backlog behavior, poll cadence/deadlines/rates/concurrency/retry policy, and whether accepted mail is auto-dispatched or needs human approval (plus sender/retention rules). Supply the hostname, mailbox and login in the rule-creation request; supply the credential only through its write-only field. See [mailbox rule contract](spikes/mailbox-rule-contract.md).

## Storage and administration

`DATA_DIR/vault.key` is the private application encryption key; `vault-key.required` prevents silent replacement if it is lost. `DATA_DIR/organization.json` identifies the primary organization; `DATA_DIR/organizations/<uuid>/store.sqlite` contains its WAL database. Setup creates the owner, a mock profile, and a lead agent. Direct untrusted strings are never used as directory components. The daemon takes an exclusive file lock before recovering running tasks and verifies the audit before serving.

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

## Agent route selection

Agents created after migration029 default to `cost_aware`; pre-existing agents retain the historical `fixed` default. An explicit route configuration always overrides that per-agent default, and already queued tasks keep their frozen selection. `PUT /v1/orgs/{org}/agents/{agent}/route` accepts `selection` values `fixed`, `least_used`, `least_busy`, and `cost_aware`; omitting selection on this full-replacement request retains the legacy `fixed` behavior, so clients should send the value returned by GET. Cost-aware selection ranks only links with explicit configured profile prices, using the target agent's complete provider-reported input/cached/output token totals from the rolling seven-day window (latest 1000 observations). Frozen link order breaks ties. Missing observations, any missing eligible profile rate, or arithmetic overflow preserves the first eligible frozen link and records a `route_selection_unranked` task event; this is an estimated default, not a cheapest-provider guarantee. `never` links are excluded, `ask` still waits for approval, and runtime login, consent, availability, quota and UTC-window checks continue to apply.

## Structured task results

Administrators configure organization-local fixed primitive-field schemas with `GET`/`PUT /v1/orgs/{org}/result-schemas`. They assign allowed schemas per agent with `GET /v1/orgs/{org}/agents/{agent}/result-schemas`; the assignment is organization-local and reports `schema_ids` and `revision`. `PUT` accepts `{"schema_ids":["<schema UUID>"],"expected_revision":0}` and returns the updated assignment. It is an admin write, audited with identifiers only, and uses optimistic revision checking; a stale revision returns `409`. An identical assignment is idempotent. Empty `schema_ids` clears an existing assignment. The first nonempty assignment uses expected revision `0` and creates revision `1`; at most 100 schema IDs may be assigned.

Task execution is authorized against the currently assigned schema using the running task's persisted agent ID and organization-local database, at the moment the result is submitted. A task without an explicit matching assignment is denied. Reassigning or clearing schemas therefore affects later submissions, including already-running tasks. Schema definitions freeze after first use. Collection reads remain admin-only and bounded.

## TOTP MFA

Authenticated self-service, with password reauthentication and the same bounded Argon2 execution:

- `POST /v1/orgs/{org}/auth/totp/enroll`, JSON password: creates a ten-minute pending enrollment; returns base32 secret, provisioning URI and expiry once (`no-store`). Active MFA cannot be overwritten this way.
- `POST .../auth/totp/confirm`, JSON password/code: activates the pending secret, returns `{authentication:{token,info},recovery_codes:[...]}`. All previous tokens are revoked. Eight high-entropy recovery codes are delivered once; only their hashes are stored.
- `POST .../auth/totp/disable`, JSON password/code: accepts an unused authenticator or recovery code, removes MFA and revokes all existing tokens. Log in again afterwards.
- Login accepts optional `code`. Once MFA is active, password alone is insufficient. Accepted TOTP steps are monotonic and consumed transactionally, including concurrent requests. Recovery codes are deleted atomically after use.

Algorithm: SHA-1, six digits, thirty-second steps, one adjacent step of skew. Enrollment confirmation consumes its code: subsequent login must wait for a new step or use an unused recovery code. Passkeys are not implemented; TOTP is the initial second-factor method.

TOTP secrets use versioned XChaCha20-Poly1305 envelopes with random 24-byte nonces and user/purpose-bound authenticated data. `vault.key` (32 random bytes, mode 0600) is atomically published under DATA_DIR; owned key/plaintext buffers are zeroized. This protects a database-only disclosure, not an attacker who can read the entire DATA_DIR or running process. SQLite-only backup does not include this key: encrypted secrets require the original key on restore. Full-server encrypted backup/key rotation remain future work. Never paste the key into chat or logs.

`sh scripts/check-core.sh` now also runs scripts/smoke-mfa.py against actual binaries. It verifies enrollment, replay rejection, recovery-code single use, token revocation, restart, persistent throttling, and fail-closed startup after key loss using temporary data only.

## Mechanical execution and task failure

POST tasks accepts optional `execution`, defaulting to `{"kind":"mock"}`. For token-free transformations use `{"kind":"mechanical","operation":{"op":"sha256"}}`, `json_validate`, or `{"op":"json_select","keys":["field"]}`. The task's input is still a string. SHA-256 returns lowercase hex; validation returns normalized JSON; selection returns only explicitly named top-level object fields. No operation invokes a shell, filesystem, model or network. Inputs are capped at 32 KiB; selection at 100 literal keys of at most 200 bytes each. Missing fields/invalid JSON fail without echoing content into the error.

Execution configuration participates in the idempotency contract. Reusing the same key with a different execution returns 409. Migration 004 preserves old tasks as mock execution. Task responses include execution and an optional stable error key. A driver error now commits a failed state, failed SSE event and audit row; it does not stop the worker. Storage failures remain fatal to avoid falsely reporting task completion.

## Profiles and agent bindings

`GET/POST /v1/orgs/{org}/profiles` lists metadata or creates a profile. Creation requires admin role/scope and JSON `{name,kind,subscription_opt_in?}`; kinds are mock, claude_cli, codex_cli, openai_endpoint and acp. Claude subscription opt-in defaults false and is explicit per profile. It never makes an unavailable runner available. Responses wrap profile metadata with execution_available and unavailable_reason. CLI runtime availability depends on the host sandbox, pinned CLI and isolated login; ACP availability additionally requires the fixed operator-provisioned binary. Use the owner-only runtime endpoints described in [UI integration](ui-integration.md). Readers may list; guests cannot enumerate profiles. See [ACP runtime requirements](acp.md).

`GET/POST /v1/orgs/{org}/agents` lists/creates agents; creation takes name/profile_id and requires admin. `POST /v1/orgs/{org}/agents/{agent}/profile` rebinds with profile_id. Names are labels, never paths. Cross-organization/missing profile IDs fail lookup.

POST tasks accepts optional agent_id (defaults to lead), and optional `execution:{kind:"agent"}` to use its bound profile. Migration 005 attaches old tasks to the existing lead/mock profile. Each newly queued task captures both agent ID and profile ID: rebindings affect future tasks only. Agent execution uses the captured profile kind; unavailable CLI execution records a durable failure. There is no implicit mock substitution for a CLI profile. Mechanical execution remains a non-LLM data operation.

Profile directories are generated solely from UUIDs under the organization's profiles directory: separate home/config/workspace directories, mode 0700. No credentials are imported. Existing symlinks at these private directory paths are rejected. `serverctl profile-paths <uuid>` reads an administrator token on stdin and returns local operator paths, not credential values. This provisions storage. Browser provider onboarding and constrained CLI execution are described in [UI integration](ui-integration.md); an actual isolated provider-account response and approval/MCP round trips remain unverified.

## Server-owned sessions and memory

- `GET/POST /v1/orgs/{org}/sessions`: list visible sessions or create with title, optional agent_id and shared (default false). Sharing requires admin; ordinary session creation requires write scope/role.
- `GET /sessions/{session}`: metadata, summary and revision. Guests see only shared sessions.
- `GET /sessions/{session}/messages?before=<id>`: latest 100 messages, chronological publication order, with a cursor for older history.
- `POST /sessions/{session}/messages`: content, optional approval (default true), optional `deferrable` (default false), and Idempotency-Key header. A deferrable task uses least-busy route selection and waits durably while all eligible profiles are active. Atomically appends the user message and enqueues an agent task; repeats do not duplicate history. Server assigns roles; a supplied role field is rejected.
- `POST /sessions/{session}/summary`: summary (up to 8 KiB), expected_revision; stale updates return 409. Summary is user-authored data, never server instructions.
- `GET /sessions/{session}/context`: bounded latest history/summary preview, trust=untrusted_data and frozen=false.
- `GET /tasks/{task}/context`: context for that task, or 404 for non-session work. On first claim it is persisted with frozen=true; retry/recovery reuses it.

Tasks persist an explicit enqueue sequence; a session's earlier unfinished task blocks later turns, including awaiting approval. Other sessions can proceed. Queue ordering no longer depends on random UUID sorting within the same second. Each task snapshots profile, summary and enqueue revision. First claim captures logical user/assistant turns through the task's own user message, including earlier replies published later, but excludes future user turns and its own answer. Completion appends one assistant message in the same transaction as task/event/audit; duplicate completion cannot duplicate a reply.

Context content is bounded to 32 KiB (metadata excluded), at most 20 recent messages and at most 8 KiB summary, with UTF-8-safe truncation reported explicitly. Session previews use a consistent SQLite read transaction. Context is passed through the driver interface as structured data; the mock driver still returns a deterministic echo. Mock handoff tests demonstrate server-side history preservation, not real-model memory or prompt-injection immunity. The CLI runner receives the bounded server context; actual provider responses and provider-native resume remain unverified.

## First-run setup and task rejection

`serverctl wizard sl` or `serverctl wizard en` creates the owner, first organization and initial profile through local bounded prompts; see [first-run.md](first-run.md). It cannot be called over HTTP and refuses an existing setup. Terminal passwords are hidden; the initial token is intentionally delivered once to the operator.

`POST /v1/orgs/{org}/tasks/{task}/reject` requires admin role/scope and an awaiting_approval task. It atomically records failed state, approval_rejected error, an event and audit entry; later session work can proceed. Repeated rejection or rejection after execution starts returns 409.

Telegram activation/delivery resolution endpoints are documented in [channels.md](channels.md), including the explicit uncertainty decision. New API blocking work returns 503/service_stopping once graceful shutdown starts; already issued writes are drained while the daemon retains its lock.

## Browser clients and provider connections

See [ui-integration.md](ui-integration.md) for orgless login, auth/me, explicit CORS, observed runtime capabilities, immutable human-owned profiles/consent and short-lived provider onboarding sessions. Connection URLs/codes are intentional owner-only authorization challenges with no-store responses; raw CLI output is never returned. Actual provider account verification requires a user login on a supported sandbox host. Profile list execution_available is null for an unobserved CLI profile; query its runtime endpoint.

## Token budgets

- `GET` / `PUT /v1/orgs/{org}/budgets/organization`: administrator-only organization token budget. PUT accepts `{"limit_tokens":1000,"expected_revision":0}`; `limit_tokens` may be null to clear the threshold. Revisions prevent stale writes and changes are audited.
- `GET` / `PUT /v1/orgs/{org}/agents/{agent}/budget`: the equivalent per-agent policy.
- `GET /v1/orgs/{org}/budgets/organization/usage` and `GET /v1/orgs/{org}/agents/{agent}/budget/usage`: administrator-only total of complete provider-reported input plus output tokens in the preceding rolling seven days.
- `GET /v1/orgs/{org}/usage/planner`: administrator-only, read-only report with four rolling seven-day windows and up to 64 profiles. `profiles_truncated` signals omitted profiles. `projected_need_tokens` is the integer mean of up to three prior weekly organization totals, including only weeks with at least one provider-reported attempt and no unmeasured provider attempts; it remains null when no qualifying history exists. It reads aggregate execution metadata only and never inspects task content. A `configured_token_budget_headroom` suggestion is returned only when the current window is fully measured, a configured threshold exists, and the remaining threshold exceeds this projection.

Policies are explicitly `observe_only`; limits do not block tasks. The forecast is a simple historical baseline, not an AI prediction or guarantee. It does not estimate provider price or query provider subscriptions; provider quota remaining, quota percent and EUR cost remain null. Missing or incomplete current/prior observations suppress the affected headroom, projection or suggestion. No alert, task action, external call, or background write is performed.

`GET /v1/orgs/{org}/inefficiency` reports repeated normalized inputs, near-duplicate inputs, repeated fixed failure keys, and provisional ping-pong/no-progress signals over a rolling seven-day window. It samples at most 200 recent tasks and 200 completed bus requests, skips inputs larger than 2 KiB, and returns counts, a content-free `basis` code, and at most eight task IDs per signal. Exact content fingerprints use an ephemeral keyed HMAC. Near-duplicate detection compares bounded in-memory word-bigram sets with a provisional 80% Jaccard threshold and a four-token minimum; neither content nor fingerprints are returned or stored. Ping-pong uses only completed calls whose sender task is tied to a collaboration dispatch and message owner in the same room. It requires two calls in each direction between the same agent pair and at least four distinct sender tasks, and does not inspect request or response content. The no-progress proxy considers currently completed tasks created in the seven-day sample: at least three `running` events among the latest 20 events, no structured task result, no artifact transfer, and at least two qualifying tasks for the same agent. It reads event kinds and existence flags only, never event data, output, result JSON, artifact digest, or task text. `basis=repeated_runs_without_structured_outcome` describes this heuristic; it is not a judgment about the correctness or usefulness of free-text output. Both heuristics are provisional. The endpoint is admin-only and strictly observe-only: it does not mutate task state or trigger corrective actions. Usage-to-progress signals, threshold calibration, and graded actions remain unresolved F4 work.

## Organization collaboration and manual bridges

[Organization collaboration](collaboration.md) documents shared purpose/instructions, the bounded agent directory, metadata-only departments, organization/group rooms, immutable node binding and explicitly enabled proactive queue dispatch. Private-room task details and SSE follow current room membership.

[Manual organization bridges](organization-bridges.md) document bilateral approval, dedicated receiver credentials, HTTPS target configuration, explicit outbox sends, manual inbox review and uncertainty resolution. A bridge credential authenticates only the receiver inbox path; ordinary API access still requires a general user token. No cross-organization forwarding or sending is automatic.

## Per-profile and per-agent usage

Administrators can read `/profiles/{profile}/usage` and `/agents/{agent}/usage` under the organization path, with an optional `before` sequence cursor. Pages contain at most100 execution attempts, their lifecycle states, optional provider-reported token counts, and any explicit per-profile price snapshot. They contain no prompts or answers. Unknown token data and quota percent remain null; EUR cost is null unless measured tokens and a captured rate schedule are both available.

Admins can GET or PUT `/profiles/{profile}/pricing`. PUT requires `expected_revision` and `rates` with decimal-string fields `input_eur_per_million`, `cached_input_eur_per_million`, and `output_eur_per_million` (up to six fractional digits). Rates are administrator estimates for that profile, not provider billing facts. Each execution attempt snapshots the current rate revision at start; only complete provider-reported token counts produce `cost_eur`. The estimate is rounded to six decimal EUR places. A missing price schedule or token observation stays null. See [execution observations](usage.md) for lifecycle, authorization, pagination and accounting limits.

## Binary artifacts

Administrators can upload opaque binary data with `POST /v1/orgs/{org}/artifacts` using `Content-Type: application/octet-stream`. The raw request body is limited to 32 MiB. A successful response is `201` JSON containing the content-addressed `sha256` digest and `size_bytes`. Download an organization-local blob with `GET /v1/orgs/{org}/artifacts/{sha256}`; the response is the original bytes as `application/octet-stream`. Both routes require an administrator bearer token, write/read through the audited organization store, and set `Cache-Control: no-store`. Callers never supply filesystem paths. Sharing a digest with another agent is not supported by these endpoints; recipient authorization is not yet implemented.

## Task queue and history

`GET /v1/orgs/{org}/tasks` lists visible task summaries with optional state/before/limit filters (default50, maximum100). States include `awaiting_approval`, `waiting_bus`, `waiting_question`, `queued`, `running`, `completed`, and `failed`. A bus-waiting sender or question-waiting owner is included only by its matching filter and omitted from `queued`. The endpoint omits prompts/answers and applies guest/shared and current private-group permissions before pagination. This lets a UI discover jobs after login or restart without retaining every task ID locally. See [task listing](tasks.md).

## OpenAI-compatible endpoints

The `openai_endpoint` profile kind uses owner-only GET/PUT `/profiles/{profile}/endpoint` configuration. It defaults off. Local sources require literal loopback origins; API-key sources require HTTPS, a key and explicit billing opt-in when enabled. Keys are write-only/encrypted and a full PUT without a key clears it. The runtime route reports configuration eligibility without claiming remote health or quota. CLI OAuth connection routes reject endpoint profiles. See [endpoint configuration and limits](endpoints.md).

For automatic collaboration, only enabled local endpoints are eligible. The profile owner must PUT `{enabled:true}` to `/agents/{agent}/collaboration-consent`, independently of organization proactive policy. Unconfigured/disabled/API-key endpoints reject enabling consent with400. Every endpoint PUT revokes existing grants; previously dispatched tasks also require the captured configuration revision before execution/publication. API-key endpoints remain manual-only.
## Central diagnostics

Owner-only server-wide GET `/v1/orgs/{org}/diagnostics` exposes bounded metadata pages with node/kind/severity filters, current node identity and storage-drop counters. Each API response carries a fresh `X-Request-ID`, exposed to explicitly allowed browser origins. Error payloads stay redacted.

Owner-managed `/diagnostics/grants` and `/diagnostics/target` connect multiple installed machines to one HTTPS collector. Receiver ingest is `/v1/diagnostics/ingest` and accepts only a dedicated, expiring source-node/org-bound credential; it cannot authorize ordinary APIs. Forwarding defaults off, encrypted configuration persists through UI logout, current owner roles and explicit grant revocation remain enforced. See [diagnostic setup, UI fields, retention and limits](diagnostics.md).
