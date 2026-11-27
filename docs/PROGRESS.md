# Implementation progress

Status vocabulary: DONE only with evidence; PARTIAL; NOT DONE; COULD NOT TEST (external prerequisite).

## Step 0
- [x] Save supplied guide and project rules.
- [x] Inspect tools, authentication status only, GitHub and crates.io reachability.
- [x] Complete preflight report (`docs/preflight.md`).

## Step 1 — spikes
- [ ] S1 Claude headless, resume, approvals, MCP, profile isolation, statusLine/rate limits.
- [ ] S2 Codex headless/app-server, approvals, MCP, profile isolation, rate limits.
- [ ] S3 Linux sandbox in Docker.
- [ ] S4 Optional sibling containers and host path mapping.
- [ ] S5 OpenMausBot architecture/license/build and fork vs rewrite.
- [ ] S6 Crate selection, smoke tests and license/advisory checks.
- [ ] S7 SQLite WAL, tenant isolation, backup while writing.
- [ ] GPU documentation/prerequisites and spike summary.

## F1 — core
- [x] Types, typed errors and role policy (core/auth tests).
- [x] SQLite migrations, per-organization stores, online backup (four store tests).
- [x] Argon2id login, persistent throttling, scoped token lifecycle, TOTP MFA/recovery, audit verification (19 tests + core/MFA process smoke).
- [x] REST, SSE and generated OpenAPI (API integration + actual-process smoke).
- [ ] Mock and real constrained Claude/Codex invocation implemented with personal profiles/login checks; actual provider-account response/resume/approval/MCP verification COULD NOT TEST.
- [x] Linux Landlock ABI6/seccomp helper with fixed self-test: native Linux CI verifies enforcement. Local LinuxKit lacks the kernel feature and correctly fails closed; vendor startup compatibility is tracked separately below.
- [x] Default-off Telegram channel: encrypted configuration, explicit activation, scoped service identity, durable ingest/outbox, supervised polling/delivery and uncertainty resolution (fake/local transport tests; real account COULD NOT TEST).
- [ ] Mock daemon, localized setup, profile/agent metadata, separate private directories and real runner configuration/provider onboarding are implemented. Actual isolated provider-account login and response remain COULD NOT TEST.
- [x] Durable queue, task approvals/events, lead binding, mechanical SHA-256/JSON operations, persistent sessions/history and summary/context (basic memory layers 1/2) verified.
- [ ] Docker/Compose/PUID/PGID/healthcheck and CI verified on Desktop ARM64, including isolated Compose boot; Linux host-network/TrueNAS variant remains unverified.
- [x] scripts/gate-f1.sh passes the guide's mock-allowed core/container acceptance; real account/model verification remains COULD NOT TEST.

## F2 — accounts, memory, local agents
- [x] Default-off, owner-configured OpenAI-compatible text endpoint driver, verified with fixed loopback HTTP fixtures. Actual local model installation/GPU and live provider responses remain COULD NOT TEST.
- [x] Admin route-chain API with revision/audit checks, frozen enqueue snapshots (including collaboration tasks), runtime availability/login checks, UTC hour windows, endpoint/bot/link API-key consent, fail-closed unknown usage filters, explicit quota fallback, per-profile attempts and session continuity (local daemon fixture passes). Actual CLI quota percentages/signals remain COULD NOT TEST.
- [x] Admin-controlled `fixed`/`least_used`/`least_busy` route selection. Least-used claims select from the task's frozen non-`never` links using provider attempt counts in a rolling seven-day window; least-busy selection checks active attempts and persists a queued exponential retry capped at30 seconds if every eligible profile is occupied. Frozen order breaks ties, and `ask` still requires approval. Store tests cover idle wake after reopen, no phantom attempts, session context, `never` exclusion, approval, and the active-attempt index migration. The daemon remains single-worker; concurrent-load behavior is exercised through durable store fixtures.
- [x] Durable per-attempt token observations and administrator per-profile/per-agent usage API. Explicit revisioned per-profile prices are now snapshotted at attempt start and produce a six-decimal EUR estimate only when tokens are measured; no schedule/usage still means null. These are operator estimates, not provider billing facts, and do not drive route selection or budget enforcement.
- [x] Opt-in `cost_aware` route selection is implemented as a bounded estimate: it ranks frozen non-`never` links only when the target agent has complete provider-reported token observations in the preceding seven days and every eligible profile has an explicit configured price. Frozen link order breaks ties. Missing mix/rates or arithmetic overflow keeps the first eligible manual link and emits one durable unranked event/audit; `ask` remains approval gated, and normal runtime login/consent/window/quota checks still apply. Store/API/migration tests and the full F2 checks pass; actual cheapest-provider billing remains unverified.
- [x] Migration029 preserves `fixed` as the default for existing agents and gives newly created agents (including the lead and collaboration-created agents) a `cost_aware` default. Explicit route settings take priority, old snapshots remain unchanged, and new tasks freeze the selection. This is a configured-rate estimate that falls back to manual order until prices and measured mix exist, not a provider billing guarantee.
- [x] Administrator organization/agent token thresholds and rolling seven-day provider-reported token totals. Optimistic revisions and audit are transactional; mode is observe-only and no EUR/quota is inferred. API/store tests pass. This does not implement the weekly planner or login alerts.
- [x] Read-only administrator weekly usage planner: four rolling seven-day windows, up to 64 profiles, observed provider-reported totals, and a bounded next-week demand baseline (integer mean of up to three prior complete weekly organization totals). It never reads task content; no qualifying history stays unknown. Observe-only configured-budget headroom is suggested only when current measurements are complete and remaining threshold exceeds the projection. Provider quota/price remain unknown. Store/API tests cover complete, absent and incomplete history.
- [x] Optional per-task `deferrable` flag, default false, persisted in migration024 and covered by idempotency. A flagged task uses least-busy selection even when its agent route uses another selection policy; it waits durably while eligible profiles are busy.
- [x] Basic observe-only inefficiency report at `GET /v1/orgs/{org}/inefficiency`: admin-only, tenant-local, seven-day window, bounded 200-task sample, repeated normalized inputs and fixed failure keys. Fingerprints are keyed, computed in memory, never persisted or returned; response contains only signal counts and bounded task IDs. It does not change tasks or run corrective actions. This is F2 groundwork, not the full F4 detector.
- [x] Multiple isolated profiles, router/fallbacks, context/handoff, endpoint driver and fixed-binary sandboxed ACP v1 client. Local ACP SDK/protocol fixture passes; the operator-provisioned ACP executable and real model/account behavior remain COULD NOT TEST.
- [x] Typed per-user response language/detail preferences with authenticated API, revision checks, audit and frozen untrusted task context; store defaults/revision/audit test and UI/API handoff docs are complete on branch `codex/user-response-preferences`.
- [x] When every route link is skipped only because its configured UTC hour window is closed (or it is `never`), persist the exact next opening as a durable task wake time; on the first due claim after restart, emit one replayable `route_window_opened` task event before `running`. Generic retries do not emit it. Store/SSE contract tests cover this; there is no out-of-band OS push.
- [ ] Local model installation/GPU caps, proactive login-expiry alerts, safe optional containers, and remaining F2 checklist items. Current runtime status can report `provider_login_required` when checked, but providers expose no verified expiry timestamp for proactive alerts. New agents default to estimated `cost_aware` selection; exact provider billing cost remains unverified.
- [ ] `scripts/gate-f2.sh` exercises known local acceptance and fails while internal F2 gaps remain; live provider accounts/signals and destination GPU/TrueNAS behavior are reported as COULD NOT TEST.

## F3 — collaboration
- [x] Exactly one persisted task owner per shared-room message; owner-only claim and runtime authorization rechecks are present.
- [x] Result-schema assignment, room-scoped bounded chat questions, durable task question suspension/answer/expiry wake and same-task restart resume, and lead create/remove/call delegations are integrated in this branch. User-facing question labels are localized; prompt/choice data remains untrusted.
- [x] Integrated migration sequence is 036 result assignments, 037 chat questions, 038 lead delegation, 039 task question tools; `SCHEMA_VERSION=39`. A pre-DDL lineage guard fingerprints critical columns and named indexes/triggers at user_version 36–38, accepts only integrated stage shapes, and fails closed on known sibling-branch collisions or incomplete shapes.
- [x] Structured task results satisfy the implementation guide: administrators define bounded schemas and revisioned agent assignments; the fixed task tool validates against the live assignment, stores one task submission, and atomically upserts the organization-local collection by natural key. Focused assignment, validation/upsert, authorization, API, and provider-schema tests are included in `scripts/gate-f3.sh`.
- [x] Combined `cargo fmt --all -- --check`, workspace Clippy, workspace tests/doc tests and `cargo deny check` pass through `scripts/check-core.sh`; the full F3 gate passes its focused selectors and process smokes. Native CLI/ACP question-tool reachability and the Docker endpoint smoke remain COULD NOT TEST. The implementation-guide acceptance does not require those live external environments.
- [ ] Presence of any durable database opened under standalone branch migrations 036/037/038 is unknown; do not inspect DATA_DIR or assume none exist. The guard prevents known collisions from auto-migrating. If operators identify such a database, stop and establish its provenance/backup and an explicit compatibility procedure before any conversion.

## F4 — automation
- [ ] Schedules, signed webhooks, MCP, scripts, compaction/skills, mechanical triggers, usage planner, bounded loops.
- [ ] IMAP/SMTP, full backups/retention, observability, observe-only protection, dashboard/widget schemas.
- [ ] scripts/gate-f4.sh.

## F5 — extensions, server only
- [ ] Browser/computer use, optional view-first remote desktop sessions with separately granted input control, optional Discord/Slack, rich blocks, dashboard agent, mutual-TLS remote nodes, optional Composio.
- [x] Added an isolated F5 groundwork contract for organization-local approved node certificate SHA-256 fingerprint pins: strict lowercase 64-hex validation, opaque node UUID binding, revision-checked admin enrollment/rotation/revocation, transactional audit, bounded outer-DER framing, and pin comparison with org/node scope checks. This is not full X.509 validation, and comparison is not claimed constant-time. API tests cover admin/member/reader roles, cross-organization access, redacted fixed responses, rejected certificate material/expiry fields, stale revisions, and independent tenant pins. Store tests cover atomic audit-failure rollback. On 2026-11-27, seven focused metadata selectors, workspace fmt, Clippy, all workspace tests (141 store tests plus doc tests), cargo deny, and `scripts/gate-f3.sh` passed. The metadata model has no pin-expiry field; certificate validity must be checked by a future standard TLS verification path, and an additional admin TTL policy remains unspecified. Local migration040/SCHEMA_VERSION40 are provisional and branch-local, not a globally integrated order. Sibling branches have divergent migration040 files; see Q13 and `spikes/f5-node-certificate-fingerprint.md`. Neither baseline metadata checks nor local lineage checks validate unseen migrations, integrated ordering or deployed network enforcement.
- [ ] PARTIAL draft on `codex/f5-node-mtls-transfer`: branch-local Rustls client/server transport requires CA-validated mTLS plus a current organization/node certificate pin read from the caller-selected organization store, then exchanges one <=1 MiB SHA-256-framed payload over loopback only. The receiver rejects oversized declared lengths before allocation, verifies checksum before exposing bytes and rejects trailing data; a stalled one-shot transfer sends a bounded TLS close and consumes the session. All twelve focused selectors passed: eleven daemon selectors and one store pin lookup. Required fmt, workspace Clippy (`-D warnings`), workspace tests, cargo-deny and `scripts/gate-f3.sh` also passed on 2026-11-27. This remains a transport proof, not a production integration: no daemon startup listener, remote node agent deployment, task-artifact authorization/storage, credential provisioning, active-session registry or revocation-to-close path. See `spikes/f5-node-mtls-transfer.md`. Existing reqwest bridge/diagnostics/OpenAI clients are different trust domains; no custom insecure verifier was added.
- [x] Required quality commands passed on 2026-11-27: `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo deny check`.
- [x] `sh scripts/gate-f3.sh` and metadata-only `sh scripts/gate-f5-node-certificates.sh` passed on 2026-11-27. The full `sh scripts/gate-f5.sh` is not present and must be implemented before F5 phase completion; the metadata sub-gate does not prove network enforcement.
- [ ] Remaining blockers: migration order/operator DB-lineage confirmation unresolved; local migration040 requires renumbering with the chosen stack; Q14 listener/trust/identity choices block operational enablement; daemon startup integration, credential provisioning, task artifact authorization/storage, revocation-driven active connection closure, supported-host verification, other F5 modules and the full F5 phase gate remain incomplete.

No web UI, voice, 3D or business-specific bots are in scope.

## Latest verification
Current integration checkpoint (2026-11-26): branch `codex/f3-integration` uses locally cached result-lifecycle ref `575b7d2`; origin fetch was blocked by unavailable GitHub credentials, so latest remote status is unconfirmed. In-memory Python SQLite smokes passed for ordered migrations 001–039 and the exact schema22 reset SQL plus tail reapplication (final user_version39 and all F3 tables). Final `scripts/gate-f3.sh` selectors and `scripts/check-core.sh` completed: format, Clippy, workspace unit/doc tests, cargo deny and process smokes passed; gate exit1 is intentional for the remaining structured-result lifecycle. The Docker endpoint smoke was syntax-checked but not run. No commit or push because the gate did not return success.

Historical verification only: `sh scripts/gate-f3.sh` on schema035 completed focused F3 tests, workspace format, Clippy with `-D warnings`, workspace tests/doc tests (287 passed), `cargo deny check`, build and all eight process smokes. Its final status is intentionally nonzero (exit 1) because delegation, chat questions/buttons and full result lifecycle remain incomplete. Migration035 departments API test covers authorization, idempotency, membership metadata-only behavior, deletion rules and audit. Docker endpoint collaboration smoke passes locally after extending its CI wait and adding bounded diagnostics; GitHub container CI still needs a fresh rerun. The root OpenAI-compatible adapter has not been exercised against a live endpoint. Real provider accounts/quota signals and destination GPU/TrueNAS remain COULD NOT TEST. No live model calls, merge, or deployment.

Latest F3 result-collection slice: schema033, fixed-field validation, one immutable task submission, and atomic natural-key upsert; schema registry and collection reads are authenticated/admin-only with bounded keyset pagination. Recipient writes recheck current bus deadline, room membership, execution grant, current user/profile, and frozen task profile binding in the same transaction. Tests cover grant revocation after claim, audit rollback, idempotency/conflicts, upsert revisions, restart, two-page cursor traversal, API role limits, and migration22→33. Focused store/API tests and Clippy passed; parent will run the combined full F3 gate and independent review. The earlier bounded tool slice `f495fb1` had a full gate that passed local checks then intentionally exited1 for remaining F3 scope.

### F3 departments metadata — 2026-11-25
- Added migration035 and organization-local admin APIs for bounded department labels, descriptions, and agent membership. Authenticated readers may list; owner/admin mutations are audited and revision-checked. Creation is idempotent by key/request body; deletion requires no members. Department membership is metadata only.
- Focused API/store/migration verification is pending; parent will run the workspace gate.

### F3 durable sender continuation — 2026-11-25
- Added schema034 tool-intent/result checkpoints and a one-request suspension marker. Same sender task returns to the queue only after the bus request becomes terminal; response publication and sender wake share a transaction. Active markers are excluded from claims, while API GET/list report the projected `waiting_bus` state despite the existing tasks.state CHECK constraint.
- Sender can grant its artifact to the queued recipient before yielding, then resumes with bounded prior tool history plus `RequestFinished`; the OpenAI-compatible adapter replays historical send calls but does not offer or accept a fresh send during continuation. Artifact tool payloads are 32 KiB, separate from the 32 MiB admin artifact API.
- Focused daemon A→B→A continuation test, expiry wake test, endpoint continuation replay test, migration22→34 test, and both migration reset tests passed. `sh scripts/gate-f3.sh` ran all focused F3 tests, workspace fmt/Clippy/tests/doc tests, `cargo deny check`, build and eight process smokes. It intentionally exits 1 while F3 scope remains partial. `git diff --check` and `cargo fmt --all -- --check` pass. Usage is recorded before suspension in a separate transaction; the crash interval is documented.

### F2 deferrable tasks, observe-only signals, and F3 artifact storage — 2026-11-25
- Added a default-false per-task `deferrable` flag, persisted by migration024 and honored through API/session enqueue, idempotency, and least-busy routing. Store/API tests cover default and explicit behavior, durable deferral, and replay conflicts.
- Added admin-only `GET /v1/orgs/{org}/inefficiency`: bounded seven-day/200-task sample, repeated normalized inputs and fixed failure keys, temporary keyed HMAC fingerprints, max 10 groups and eight IDs each, no content returned or stored, no task changes. Migration025 adds and tests the `(created_at,id)` index. This is F2 observation only; near-duplicates, ping-pong, usage-to-progress and graded actions remain F4.
- Added an organization-local SHA-256 artifact blob primitive, 32 MiB limit, private directories, atomic publication, verified reads, and audited same-organization handoff references. Blob reads are admin-only until recipient ACLs exist. (The follow-on API routes are captured in the next milestone below.)
- SQLite transaction and foreign-key guidance consulted: AI vault `Library/Programming/SQL/SQLite Docs/lang_transaction.md` (IMMEDIATE write transaction for atomic grant/check) and `foreignkeys.md` (persist task/agent/room references as constraints).
- `sh scripts/gate-f2.sh`: all 251 workspace tests, fmt, clippy, `cargo deny`, build, eight process smokes and local quota-fallback smoke passed; it exited1 deliberately after stating internal F2 gaps remain. Standalone core smoke output: `PASS: mock HTTP/SSE, restart queue, approvals, roles, tenant store, backup, audit tampering and exclusive daemon lock`.
- Sources consulted while implementing/reviewing SQLite and artifact behavior: AI vault `Library/Programming/SQL/SQLite Docs/lang_select.md` and Rust Cookbook SHA-256 guidance. No API secrets or model calls were used.
- Next: complete the integrated F2/F3 checks and record the subsequent artifact API/window-wake milestone; continue F2 before F3–F5. No merge/deploy; PR #2 remains draft for review.

### F2 durable route-window wake and F3 artifact HTTP API — 2026-11-25
- When all route candidates are skipped only for closed configured UTC windows or `never`, persist the earliest next window opening as `not_before`; mixed causes retain the ordinary bounded retry. Daemon unit tests cover daytime, overnight windows, exact hour boundary, `never` fallback and mixed reasons; a store test proves wake persistence across reopen without adding an execution attempt.
- Added administrator-only raw binary artifact upload/download endpoints. Upload authenticates before reading the body, requires octet-stream, enforces 32 MiB, and returns SHA-256 plus byte count; download verifies and returns the original bytes. Test covers unauthorized/reader denial, oversize, media type, known digest, bytes and no-store. OpenAPI declares both routes.
- F3 remains incomplete: the endpoints do not grant recipient access, attach artifacts to tasks, or deliver bytes between agents. The whole combined source still requires the mandatory full check and fresh CI before reporting verified commit status.

### F3 task-scoped artifact transfer — 2026-11-25
- Migration032 stores immutable grants that bind the verified blob digest/size to a running sender collaboration task and one exact recipient task (same room, distinct eligible agent). Recipient tasks can be owned collaboration dispatches or active bus requests from that sender task; arbitrary user-selected agent-only grants are rejected.
- `read_artifact_for_task` requires the exact recipient task to be running, rechecks task/token authority and current room membership, verifies the stored size and re-hashes bytes, and audits only the digest/task IDs. The durable grant survives restart; task completion or membership/authority revocation removes read access. Direct upload/download routes remain administrator-only.
- Store tests cover access denial before grant/claim, recipient-task-only access, duplicate grant idempotency, restart recovery, membership removal, corruption handling, and migration 22→32. No public endpoint or agent runtime artifact tool was added, so automatic artifact inclusion in model context remains NOT DONE.
- SQLite guidance consulted before implementation: AI vault `Library/Programming/SQL/SQLite Docs/lang_transaction.md` and `foreignkeys.md`. The transfer checks and audit write use one immediate transaction; cross-organization references are constrained by organization-local task/agent/room foreign keys.

### F2 explicit profile price estimates — 2026-11-25
- Added migration026, revisioned admin profile rates in decimal EUR per million input/cached-input/output tokens, and immutable attempt-level snapshots. Complete provider-reported counts plus the snapshot yield a cost estimate rounded to six EUR decimals. No default rates are inferred; absent schedule/usage keeps cost null. These rates describe an admin estimate for a profile, not the provider's model-specific billing facts.
- Added GET/PUT profile-pricing routes with optimistic revisions and transactional audit, and exposed the snapshot/revision with execution observations. Focused store/API/migration tests, OpenAPI assertions and full F2/F3 local checks pass. Gate exit1 is intentional while F2/F3 internal acceptance remains incomplete; fresh CI for this integrated commit is pending.

## Actual-process evidence
`sh scripts/check-core.sh` uses temporary DATA_DIR values and synthetic credentials. It checks mock HTTP/SSE, durable restart, approvals/rejection, roles, scoped identity/MFA, sessions/context, mechanical tasks, unavailable CLI behavior, backups, audit tampering, exclusive lock and localized first-run setup.
`docker compose config --quiet` passed; the earlier base image passed ARM64 runtime smoke. The latest wizard/gateway image also passed a fresh ARM64 Docker smoke (read-only root, PUID/PGID, wizard, default-off channels, graceful restart, SSE, backup/audit). Isolated Compose boot passed with a private volume and no network; Linux host networking/TrueNAS remain unverified. The daemon binds loopback only; no production-readiness claim.
`scripts/gate-f1.sh` executes the guide's mock-allowed core/container acceptance, including all five Docker smokes. It separately reports real account/model tests as COULD NOT TEST rather than treating a mock response as a live provider response. Native Linux CI verifies kernel enforcement and both pinned Claude/Codex versions/logged-out startup. Pure router policy is tested groundwork, not completed F2 fallback execution.

### Identity milestone — 2026-11-23
- Login, self-service token listing/issuance/rotation/revocation/logout implemented with audit and no-store responses.
- Delegation is capped by both role and originating token scope/expiry; rotation cannot extend expiry.
- Login budgets persist in SQLite and Argon2 concurrency is bounded. Unknown-account and wrong-password errors match.
- Version-one migration preserves existing credentials. Owned Secret buffers zeroize on drop.
- `sh scripts/check-core.sh`: 14 Rust tests passed plus actual-process smoke; implemented and pushed as 0e5a783. Linux CI run 45153334666 succeeded.

### MFA milestone — 2026-11-23
- TOTP pending/confirmation/disable with password reauthentication, encrypted secrets and one-use recovery codes.
- Confirmation revokes prior tokens; disable revokes all tokens. TOTP/recovery reuse is rejected atomically.
- RFC test vector and two simultaneous logins with one code tested; only one succeeds.
- DATA_DIR application key published atomically; no silent key regeneration after loss. Ciphertext tamper/identity binding tested.
- `sh scripts/check-core.sh`: fmt/clippy, 19 Rust tests, cargo-deny, build, core and MFA process smokes pass. No model calls/credential copying.

### Container and sandbox milestone — 2026-11-23
- Docker Desktop started; base image built and actual read-only-root container smoke passed (PUID/PGID, /data-only state, queue restart, SSE, healthcheck, backup, audit).
- TOTP milestone b454374 passed Linux CI 45154304243.
- Standalone S3 Linux probe compiled with fmt/clippy and tested: required Landlock/bubblewrap policies FAILED on this LinuxKit kernel. Diagnostic seccomp removal did not resolve either. No relaxed production setting chosen.
- Added an independent Linux container build/smoke CI job; pending its result. Sibling orchestration and per-agent sandbox are not implied by base-container success.

### Mechanical task milestone — 2026-11-23
- Typed SHA-256/JSON validation/top-level selection run through the durable queue, without LLMs or shell access.
- Execution configuration is persisted and part of idempotency; old tasks migrate to mock unchanged.
- Driver errors persist a failed task/event/audit and leave the worker serving subsequent requests.
- `sh scripts/check-core.sh`: fmt/clippy, 21 Rust tests, dependency checks and core/MFA actual-process smokes pass; core smoke includes successful mechanical hash and failed JSON task with live health afterwards.
- Prior container milestone 65351f0 passed Linux CI 45155520360, both core and x86 container jobs.

### Profile and agent-binding milestone — 2026-11-23
- Admin-managed mock/Claude/Codex profile metadata and agent binding API; isolated UUID-only private home/config/workspace paths, no credential import.
- Claude opt-in off by default. CLI readiness explicitly unavailable; default execution never impersonates a CLI with a mock.
- Tasks capture profile/agent IDs when queued; rebind affects future tasks only. Migration 005 preserves old lead/mock bindings.
- `sh scripts/check-core.sh`: 23 Rust tests plus core/MFA process smokes; tests cover separate paths, symlink rejection, binding snapshot, roles, actual-process unavailable CLI task and explicit bound mock task.
- Mechanical milestone 7138584 passed Linux CI 45156104487.

### Sessions and memory milestone — 2026-11-23
- Migration 006 adds sessions, user/assistant history, summary/revision, explicit FIFO sequence and context snapshots; no duplicate messages on idempotent retry/completion.
- Shared visibility, writer permissions, optimistic summary updates and untrusted-data role labeling enforced.
- First claim freezes bounded context; retries preserve it and future turns cannot alter it. Earlier replies are included even when published after a subsequent user message. Per-session ordering includes approval-blocked turns.
- Driver interface receives structured context; mock remains explicitly an echo. Actual provider memory/resume is not claimed.
- `sh scripts/check-core.sh`: 25 Rust tests + core/MFA process smokes pass. Actual-process flow covers restart/history, profile handoff, snapshot/summary preservation, future-message exclusion and role-field injection rejection.
- Profile milestone 3ee3650 passed Linux CI 45157104462 (core/container).

### Telegram reference transport milestone — 2026-11-23
- Optional/default-off codec, explicit sender/session allowlist policy, bounded HTTPS getUpdates/sendMessage transport with redirects/proxies/retries disabled and redacted errors.
- Pure plain-text Unicode-safe rendering; ignored updates still advance the proposed poll offset, but caller controls durable acknowledgement.
- Five local fixture tests; no real Telegram requests/messages and no daemon activation yet. See docs/channels.md for remaining gateway/outbox work.
- Dependency scan initially rejected CDLA root-certificate data; supplier license reviewed/retained and a package/version-specific exception added, without selecting a project license.
- Full check-core target now comprises 30 Rust tests plus core/MFA process smokes; final result recorded at commit after execution.
- Session/context milestone cbe5569 passed Linux CI 45180343952 (core/container).

### Telegram configuration milestone — 2026-11-23
- Migration 007 and admin configuration API: encrypted bot token, hidden duplicate-bot fingerprint, explicit chat/user/session mapping, max eight bots, default disabled/approval required.
- Stores only a reference to a valid member/write server token. Owner/admin authority rejected; expiry/revocation/current role checked for runtime access; rotation restricted to the same immutable member identity.
- Configuration responses never reflect credentials. No activation endpoint/daemon polling yet, no real Telegram calls.
- `sh scripts/check-core.sh`: 33 Rust tests plus core/MFA process smokes pass; tests cover encryption, duplicate bot, restricted authority, revocation, same-identity rotation and API no-reflection/default-off behavior.
- Prior Telegram transport milestone 07ca8bd passed Linux CI 45182147485 (core/container). Configuration 25e78c9 also passed both CI jobs, run 45183516839.

### Router policy foundation — 2026-11-23
- 08b9d16 pushed: typed pure routing decisions, manual chains, auto/ask/never, subscription-before-API, explicit spending consent, quota/login/usage/hour filtering and defer/unavailable outcomes.
- Eleven policy tests pass. No live observations, profile selection persistence or runtime fallback integration; F2 acceptance remains incomplete. See docs/router.md.

### First-run wizard — 2026-11-23
- Local en/sl wizard validates bounded input, hides terminal passwords, confirms them and creates the organization/owner/first profile. Atomic metadata publication under daemon lock; existing setup refused before prompts.
- Mock works locally; Claude/Codex metadata stays isolated and execution unavailable, subscription opt-in false, no provider login/credential import.
- Exact staged snapshot passed full check-core independently: 47 Rust tests plus core/MFA/wizard process smokes. Interactive terminal masking not exercised. See docs/first-run.md.

### Telegram gateway and lifecycle — 2026-11-23
- Migration 008: durable inbox/dedup/cursor and per-chunk pending/inflight/sent/uncertain journal. Explicit admin activation/delivery metadata/uncertainty resolution; approval rejection unblocks session work.
- Separate supervised polling/delivery loops recheck scoped service authority, back off on failures and complete issued operations before joining/recovery. Restart never automatically resends uncertain chunks.
- API blocking operations tracked before submission, so handler cancellation cannot release storage ownership early; shutdown closes new API work and retains daemon lock until issued writes finish.
- Combined check-core: 72 Rust tests plus core/MFA/wizard process smokes pass. Gateway tests use fake transport; HTTP codec tests use loopback only. No real Telegram account/model calls; real-account behavior unverified. See docs/channels.md.

Container evidence for gateway integration: `docker build -t botbook:dev .` succeeded (image ID sha256:442c6a9841dbcea484ab0dc89c010bd28ee15c87d5a5f271889cd768d0f8cab9; local multi-platform manifest sha256:739355ac593b935df071dca171c3e19575b2f1eb2bcb153925f09bb17b5888d9). `python3 scripts/smoke-docker.py` passed including wizard setup/reinitialization denial, default-off channels and graceful exit code zero. No actual provider calls. Router 08b9d16 and wizard a17dc6b passed both Linux CI jobs, runs 45235803361 and 45236136453.

### Compose runtime verification — 2026-11-23
- `python3 scripts/smoke-compose.py` passes using the repository Compose service plus a validated private-volume/no-network/read-only test override. Creates owner via Slovenian wizard; verifies PUID/PGID, default-off channels, mock SSE, graceful stop/restart, durable task read and audit. Cleanup removes only the unique test project/volume and is checked.
- CI container job runs this alongside direct Docker smoke. Latest full check-core still passes 72 Rust tests and three process smokes. TrueNAS hardware and production Linux host-network variant remain unverified.

### CLI output protocol foundation — 2026-11-23
- Bounded single-turn Claude JSON/JSONL and Codex JSONL decoders select final answer/session ID, preserve explicitly reported Codex token counts, reject malformed/truncated/failed/nonzero-exit output and never reflect provider diagnostics as public errors.
- Six synthetic fixture tests pass; complete check-core passes 78 Rust tests plus core/MFA/wizard process smokes. No subprocess or real provider run; I/O supervision, approval/MCP round trips and isolated login remain pending. See decisions/012-cli-output-contract.md.
- Compose milestone 7e49759 passed both Linux CI jobs, run 45237267303; gateway 150d439 passed both jobs, run 45236746997.

### UI-ready runtime implementation — 2026-11-24
- Added orgless browser login/me, exact default-off CORS, runtime capabilities and owner-only profile status/consent/provider onboarding APIs. Schema009 binds profiles to one human; another admin cannot borrow a paid profile. Busy profiles defer queued model work.
- Real CLI runner enforces pins, subscription auth, bounded stdin/stdout/stderr, process-group cancellation/join and no inherited credentials. Linux helper enforces Landlock ABI6, seccomp, resource/IPC limits; unsupported hosts fail closed. No privileged fallback.
- One image bundles Node22.23.5/Claude2.1.220/Codex0.146.0/Caddy2.11.8. Same-origin UI assets under DATA_DIR/ui; internal API loopback, published gateway loopback8090, supervised shutdown. Docker/Compose/UI smokes passed an intermediate image; final shared snapshot checks pending.
- Previous combined check-core passed116 Rust tests plus three process smokes; subsequent lease test/connection glue is being rechecked. Synthetic provider onboarding only, no real login/model response. Actual DockerLinuxKit kernel lacks Landlock, so real runtime not verified here. Native Linux isolation/logged-out CLI test is a separate strict CI job.
- Latest user also requested org/group chats, shared instructions, proactive internal collaboration, restricted inter-org communication and one machine perorg. Work is parallel; schema010/API integration remain pending and must not be presented as completed transport/scheduling.

Final base verification: check-core passes 118 Rust tests plus core/MFA/wizard actual-process smokes. Docker build and all three Docker/Compose/UI-gateway smokes pass against final compiled base (ARM64 manifest sha256:585b720a99d1e1d06a8dbf49496d0ddce7a5a246784c323588bb13e5e406308d). Static UI fixture validates orgless login/me/scope denial/task/SSE/restart and joined Caddy-failure shutdown. Model tasks are cancelled and profile-busy work deferred rather than run during login. Native strict isolation/vendor-startup job pending first CI run; real account/model response still COULD NOT TEST. Subsequent collaboration010/API files remain unlinked until this base milestone commits.

### Organization collaboration — 2026-11-24
- Schema010/011 adds shared charter/directory/node snapshots, organization/group chat history, agent provenance, explicit personal collaboration grants and bounded durable dispatch through the normal queue.
- Automatic work defaults off; policy/role/token/membership/owner consent rechecked before execution and publication. Unknown paid quota requires explicit bounded opt-in; no API-key fallback or automatic cross-org forwarding. Selection rotates toward less-recent participants; 32 configured agents fit shared context.
- Real daemon collaboration smoke passed: policy-off silence, org/group messages→queued mock tasks→agent replies/SSE, privacy/provenance/context, periodic root, restart/audit. Final combined checks are being repeated before this milestone commit. See docs/collaboration.md.
- Native CI with8dd62de now passes isolation and actualClaude version/logged-out status. Codex version remains blocked by permissions; exact nativeARM seccomp diagnostics found required anonymous STREAM socketpair, investigation ongoing without broadening policy.

Collaboration verification completed: fmt/clippy, dependency checks, build and four actual-process smokes pass. Full working-tree test run passed155 Rust tests, including6 future manual-bridge channel tests; the collaboration-only commit excludes that module and contains149 tests. Private-room task/event permissions, bounded dispatch, rotation and shared-context cap are verified. Cross-organization HTTP/store/API integration remains a separate pending step.

### Manual organization messages — 2026-11-24
- Schema012 adds dedicated immutable-purpose receiver credentials, encrypted HTTPS target credentials, reviewed inbox messages and a durable outgoing journal. General API authentication rejects bridge credentials. Explicit approval, audience/node binding, current issuer authority and expiry are checked before receipt or send.
- Sending is explicit, bounded and tracked through caller cancellation/shutdown. Failed or interrupted delivery becomes uncertain; retries and reconciliation require administrator actions. Incoming messages require local review before publication to an organization/group room.
- Full workspace checks pass168 Rust tests and four process smokes. `python3 scripts/smoke-organization-bridges.py` additionally passes actual two-daemon HTTPS with a temporary verified local CA: approval/node prerequisites, credential audience/encryption, org/group review, idempotency, revocation, uncertainty, restart and explicit retry. Both audit chains verify.
- See [bridge operations and limits](organization-bridges.md). These tests use synthetic local identities, not a real remote organization or provider account.

Bridge milestone ARM64 Docker image `sha256:652bc2cd043283244180e11c1939fdab00c9c4b9c8c3d27a41d2736cc5096ef7` passes direct Docker, Compose and UI gateway smokes. The new `scripts/smoke-collaboration-docker.py` also passes shared charter/node/directory snapshots, policy-off silence, bounded org/group mock dispatch, private task/SSE permissions, provenance, audit and graceful restart. All use disposable data and no provider requests. The image's helper correctly reports sandbox_unavailable on the tested LinuxKit kernel. These container results do not establish real CLI execution on this host.

`python3 scripts/smoke-organization-compose.py` passes two concurrent instances of the standalone organization manifest with separate projects, environment files, named volumes, networks and ephemeral loopback ports. Both independently initialize/login, keep node/charter state, reject the other instance's token and execute mock tasks/SSE. Restarting or removing one instance leaves the other healthy. All owned resources are removed; the existing BuildKit container is preserved. This verifies local deployment isolation, not actual remote-machine networking.

### Node startup configuration compatibility — 2026-11-24
- A controlled native ARM test reproduced the exact Codex startup failure (exit13, zero stdout, 204 stderr bytes) by denying only `/etc/ssl/openssl.cnf`. The helper now allows read access to that exact file and refuses a directory at that path. Other configuration files, SSL directory enumeration and writes remain denied by the fixed probe.
- Full local check-core passes168 Rust tests, required checks and all five process smokes. Linux ARM helper tests/clippy pass. Native Linux CI45443705905 now passes the mandatory kernel enforcement probe, Claude2.1.220 version/logged-out status and Codex0.146.0 version/logged-out status. No real account or model response is claimed. See decision015.

Final startup/gate verification: `sh scripts/gate-f1.sh` exited0 after168 Rust tests, required checks, five actual-process smokes, a fresh Docker build and all five Docker/Compose/UI/collaboration/organization smokes. The gate explicitly reports MOCK and separately reports actual isolated account/model tests as COULD NOT TEST, as the supplied guide permits mock acceptance when not logged in. Current ARM64 image: `sha256:f47d39cdc3e5b7cce0ee3e620c8c44f6401dc65b3d10e2230ac6a51f2da835fd`. Native Linux run45443705905 verifies enforcement and both logged-out vendor startups; container CI is tracked separately. F2 now has persisted/runtime route behavior but lacks its gate, ACP, usage/budget planning and actual account quota observations; later phases remain incomplete.

### Execution usage observations — 2026-11-24
- Schema013 journals each queue claim independently, preserving interrupted/retried/deferred attempts. Observed CLI tokens commit before publication and survive later publication failure. Terminal records and measurements are immutable; unknown measurements are never converted into quotas or EUR estimates.
- Administrator APIs page recorded attempts by agent or captured profile, without prompts, answers or provider diagnostics. Mock/mechanical work is explicitly not_applicable; successful Codex fixture usage crosses the real subprocess result interface. See [usage](usage.md).
- Full check-core passes175 Rust tests, fmt/clippy/deny/build and all five process smokes. The core process smoke verifies usage API authorization, frozen profile handoff and durable restart. A genuine version-nine schema fixture now verifies migrations without retaining future tables. Fresh Docker verification passes all five container/Compose smokes, including observed usage APIs and persistence for actual queued mock collaboration. Current ARM64 image: `sha256:0989d22f4822eaa0a05d01a696709bd9a664841c863bcbce4388db99c9b6683a`.

### OpenAI-compatible endpoints — 2026-11-24
- Schema014 adds owner-only encrypted endpoint settings and extends the execution ledger while preserving its rows, constraints, triggers, indexes and sequence high-water. Local origins require canonical literal loopback IPs; API-key sources require HTTPS, a key and explicit opt-in when enabled. Configuration defaults off; secrets have no read API.
- Manual tasks/session turns use the bounded text-only HTTP client and frozen untrusted organization/session context. CLI OAuth rejects this driver; the endpoint runtime view reports configuration eligibility, not remote health. Automatic collaboration dispatch remains excluded for this initial driver integration.
- `sh scripts/check-core.sh` passes198 Rust tests, required checks/build and six process smokes. The new real-daemon endpoint smoke verifies default-off/disable silence, owner checks, HTTP→SSE, actual fixture token counts, encrypted credential/session restart and no CLI sandbox dependency for this data-only driver.
- Docker image `sha256:0fbb615240019bd6166ed72bb357e8ec9956123bd5a4e5b4c2dff02c433cd6e3` passes the new offline Node HTTP endpoint fixture plus all five existing container smokes. Test resources were removed; the existing BuildKit container was preserved. No live provider account or AI model was used.
- See [endpoint configuration and limits](endpoints.md). Runtime fallback, budgets, actual local models/GPU, ACP and later tutorial phases remain incomplete. Previous usage milestone235e926 passed all three CI jobs, run45447927412.

### UI task queue and history — 2026-11-24
- Added GETtasks metadata pages with state filters, stable enqueue cursors, strict query validation and a 100-row maximum. Summaries omit prompts/answers. SQL applies current group membership and guest/shared visibility before pagination. Schema015 adds composite indexes.
- Full check-core passes 201 Rust tests plus all six process smokes. Store/API tests cover ordering/state/privacy/revocation/foreign tokens; actual core and collaboration processes verify pagination and hidden private-group IDs. The current Docker collaboration smoke verifies the same discovery/ACL behavior. All six Docker smokes pass on fresh ARM64 image `sha256:36ccc28c72cb0203feec614ac16f6c9a58c18014b3c4b101f48946ee5ef27416`.
- Previous endpoint milestone c6485ac now has all three CI jobs green (45454474376). Live provider accounts/models and full F2–F5 completion remain unverified/incomplete; this is UI discovery, not new execution authority. See [tasks](tasks.md).

### Local endpoint collaboration — 2026-11-24
- Enabled local endpoint profiles can join bounded organization/group discussions after explicit consent from the profile owner. Organization policy alone is insufficient. Local dispatch needs no fabricated subscription quota; API-key sources remain excluded even with billing/unknown-quota opt-ins.
- Every endpoint PUT atomically revokes personal collaboration grants and audits the revocation. Migration016 captures endpoint revision on dispatch and disables legacy endpoint grants. Changed settings reject execution/publication even after regrant or restart; a request already in flight can finish but cannot publish after consent/settings changes.
- `sh scripts/check-core.sh` passes205 Rust tests, all required checks/build and six process smokes. Four store tests cover explicit local consent, stale revisions, audit rollback, API exclusion and migration15→16. Actual daemon HTTP fixture verifies consent-off silence, owner isolation, private-group reply/context and measured usage. Fresh ARM64 Docker image `sha256:b053043e86a144937f62a88f6718e44305ea573df6b361ecd92f6967cadc2a70` passes all six Docker/Compose/UI/collaboration/organization/endpoint smokes, including consent-off silence and a local HTTP group reply with untrusted room context and reported usage. Owned resources were removed. Actual models/GPU/provider accounts remain COULD NOT TEST.

### Distributed owner diagnostics and UI handoff — 2026-11-24
- Added a separate bounded metadata-only WAL journal, server-generated request correlation, owner-only filtered/paginated diagnostics, redacted panic/error responses and lifecycle/task/channel/bridge/CLI/gateway instrumentation. No arbitrary error messages, prompts, credentials, raw provider output or request URIs enter the journal.
- Schema017 provides dedicated source-node/org-bound expiring receiver credentials, encrypted default-off HTTPS targets, optimistic configuration revisions and durable acknowledgement. Explicit service configuration survives interactive UI logout while current owner roles, grant expiry/revocation and target disable remain enforced. Source heartbeats/last-received times and clock-skew flags support the future owner UI.
- Six new store tests and two API tests pass. Full check-core213 tests+seven process smokes passes; the three-daemon fixture verifies trusted TLS, lost receipts/idempotency, logout persistence, revocation/regrant and offline backlog/restart. All seven final Docker smokes pass, including three packaged nonprivileged isolated nodes on an internal bridge without published ports. Disposable diagnostic containers/networks/volumes were removed.
- Added optional host-side HTTPS template (offline Caddy validation only), bounded local Docker log rotation and sl/en diagnostic catalogs. Owner will configure Docker/network exposure; no router/firewall/DNS/deployment changes performed. Actual physical hosts, OS/hardware failures and real provider accounts remain unverified. See [diagnostics](diagnostics.md) for coverage/retention/loss limits.
- Added [complete UI build guide](ui-build-guide.md), including screens, roles, exact contracts, SSE/reconnection, privacy, central diagnostics, acceptance checks and missing-feature matrix. Its generated appendix covers 80 OpenAPI paths/104 operations as of schema033. This is an implementation handoff, not a supplied/tested frontend. Full F2–F5 remains incomplete.

### F2 runtime route policy — 2026-11-25
- The daemon now reevaluates the immutable task route before each model attempt, checks isolated CLI login/subscription status and endpoint enablement, applies UTC windows, enforces endpoint+bot+link API-key consent, skips `never` links, and fails closed for unknown usage percentages. API-key consent is rechecked transactionally when the credential is decrypted. Unknown quota remains unknown; a configured route may be attempted without a numeric usage filter and must fall back only on an explicit quota signal.
- Added atomic route-index transitions preserving task/session identity and attempt attribution, recoverable availability/time-window deferral, and terminal handling for fixed unavailable/consent/unknown-usage cases so sessions do not remain blocked forever. The local daemon fixture now verifies quota fallback, UTC-window skipping, unknown-usage skipping and per-profile usage. `scripts/smoke-core.py` verifies unsupported sandbox tasks fail instead of silently switching drivers.
- `sh scripts/check-core.sh` exited0 on the current source: fmt, clippy `-D warnings`, workspace tests, `cargo deny`, workspace build and all eight process smokes passed. Live Claude/Codex quota percentages/signals, authenticated vendor profiles and real model responses remain COULD NOT TEST. F2 still lacks `scripts/gate-f2.sh`, ACP, deferrable least-used scheduling, local model install/GPU caps, budgets/usage planning and other listed work; do not mark F2 complete.
- Added migration021 and explicit least-used first-claim route selection, tested in the store/API. This balances attempt counts but does not defer tasks until a profile is least busy. F2 is still incomplete; the feature does not infer provider quota and its external provider behavior remains COULD NOT TEST.

### ACP v1 runtime — 2026-11-25
- Added an exact-pinned stable ACP Rust SDK v1 client over stdio, routed through the existing Linux sandbox helper. The only launch identity is the root-owned, non-symlink `/usr/local/bin/botbook-acp-agent` with fixed `--stdio` argv; no tenant executable/args, shell or Docker socket is exposed. Environment is cleared, profile directories are isolated, workspace `tmp` is created 0700, and process-group cleanup covers setup failures, timeout, cancellation and bounded-output overflow.
- Added `acp` driver kind, schema022, runtime probing/status, route availability, and API/docs integration. Migration 21→22 test verifies the migration recreates `execution_attempt_profile_started` and SQLite still selects it in EXPLAIN.
- Targeted local evidence: ACP driver tests5/5 cover bounded prompt/context, private workspace tmp and symlink rejection, in-process SDK v1 initialize→new session→prompt fixture, and process-group descendant cleanup after both failure and successful leader exit. Sandbox policy/probe tests and migration 21→22 index assertion pass. `sh scripts/check-core.sh` exited0: fmt, clippy `-D warnings`, all239 workspace tests, `cargo deny`, build and all eight process smokes.
- A separate fake ACP child process did not exchange protocol bytes with the SDK transport in this environment and was removed; no subprocess ACP handshake is claimed. The fixed production binary is not installed, so its real handshake/model/account behavior remains COULD NOT TEST; profile execution fails closed when it is absent. F2 and later phases remain incomplete; do not infer that the full backend is finished.
- Follow-up hardening validates canonical non-symlink, root-owned, non-group/world-writable `/usr`, `/usr/local` and `/usr/local/bin` parents before trusting the fixed binary. Linux-only sandbox unit coverage now rejects writable parent directories; this Darwin host cannot execute that Linux-only test. ACP docs state that Botbook provides no filesystem/terminal client tools, but the trusted agent can act internally on allowed profile paths and inherits outbound TCP 443 to any host under the existing local-driver sandbox policy. Prompts/context remain untrusted; ACP permission requests do not restrict internal behavior. Final `sh scripts/check-core.sh` retry exited0 with all240 workspace tests, fmt/clippy, cargo-deny, build and eight process smokes. The first retry had one transient `smoke-core.py` health-deadline failure; the complete retry passed. The real ACP subprocess handshake remains COULD NOT TEST.

### Deferrable least-busy route selection — 2026-11-25
- Added explicit `least_busy` selection alongside historical `least_used`. It chooses the first idle non-`never` route link, persists an exponential wake time capped at30 seconds while every eligible link has a running execution attempt, and reselects on retry. `ask` persists the chosen link and waits for approval. Waiting does not create an execution-attempt row; task/session/context stay intact. Audit/events are sampled at first and power-of-two deferrals to bound growth.
- Migration023 permits the route policy and adds a partial active-attempt index. Store tests cover two active profiles, durable queued state after reopening the store, wake after one profile frees, attempt attribution, context preservation, `ask` approval, `never` exclusion, route-policy API round-trip, and the active-attempt query plan. Combined-source `sh scripts/check-core.sh` exits0: fmt/clippy, `cargo deny`, build, 242 workspace tests and all eight process smokes. The real ACP binary and Linux-only executable-parent test remain external/host-specific; the phase gate is not complete.

### Chat questions and buttons — 2026-11-25
- Schema036 and authenticated room-scoped APIs support bounded boolean and 2–8 choice questions, question expiry, immutable one-time typed answers, idempotent retries, audit records, current room visibility checks, and localized `sl`/`en` UI labels. Prompt and choice content is untrusted display data. Focused store/API tests and migration22→36 pass.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (all130 store tests and all workspace tests pass), and `cargo deny check` pass. `sh scripts/gate-f3.sh` passes its focused checks, the full workspace suite and all eight check-core process smokes, then exits1 by design because remaining F3 requirements are still open. Agent-facing question tools, automatic wake/resume after answers, delegation permissions, and full result lifecycle remain incomplete.
