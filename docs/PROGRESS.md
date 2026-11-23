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
- [ ] AgentDriver and mock complete; real Claude/Codex profiles/drivers NOT DONE (fail-closed unavailable driver).
- [ ] Fail-closed sandbox abstraction.
- [ ] Channel abstraction and default-off Telegram codec/HTTP reference tested; encrypted admin configuration/member-token binding complete; daemon activation/durable ingest/outbox integration NOT DONE.
- [ ] Mock daemon, initial setup, profile/agent metadata API, separate private directories and serverctl paths complete; real runner configuration/login/transport NOT DONE.
- [x] Durable queue, task approvals/events, lead binding, mechanical SHA-256/JSON operations, persistent sessions/history and summary/context (basic memory layers 1/2) verified.
- [ ] Docker/Compose/PUID/PGID/healthcheck examples, CI workflow and docs added; Compose static validation passed; base Docker image/runtime/PUID/health checks passed on Desktop ARM64; Compose boot/TrueNAS remain unverified.
- [ ] scripts/gate-f1.sh passed with explicit mock/real distinction.

## F2 — accounts, memory, local agents
- [ ] Multiple isolated profiles, router/fallbacks, context/handoff, endpoint and ACP drivers.
- [ ] Local installation/GPU limits, usage/budgets, login expiry, versions, preferences, observe-only protection, optional containers.
- [ ] scripts/gate-f2.sh.

## F3 — collaboration
- [ ] Durable idempotent bus, structured results, ownership, delegation/departments, artifact store, chat questions, collections.
- [ ] scripts/gate-f3.sh.

## F4 — automation
- [ ] Schedules, signed webhooks, MCP, scripts, compaction/skills, mechanical triggers, usage planner, bounded loops.
- [ ] IMAP/SMTP, full backups/retention, observability, observe-only protection, dashboard/widget schemas.
- [ ] scripts/gate-f4.sh.

## F5 — extensions, server only
- [ ] Browser/computer use, optional Discord/Slack, rich blocks, dashboard agent, mutual-TLS remote nodes, optional Composio.
- [ ] scripts/gate-f5.sh.

No web UI, voice, 3D or business-specific bots are in scope.

## Latest verification
Latest core/identity/MFA milestone: 19 Rust tests and both actual-process smokes passed. Real CLI/sandbox/channel/session/mechanical and container acceptance work remain incomplete. Spike verdict details are in docs/spikes/SUMMARY.md.

## Actual-process evidence
`sh scripts/check-core.sh` passes fmt, clippy -D warnings, 10 Rust tests, dependency checks, binary build and scripts/smoke-core.py.
The smoke script uses a temporary DATA_DIR, no model calls and no printed credentials; tests setup, duplicate setup rejection, reader/guest denial, queued-task restart, SSE answer, approvals, generated OpenAPI, online backup, audit tampering and exclusive daemon locking.
`docker compose config --quiet` passes; image/runtime not executed. The daemon binds loopback only. No production-readiness claim.
`scripts/gate-f1.sh` deliberately fails after core checks because mandatory F1 features remain NOT DONE, rather than presenting a mock-only foundation as a completed phase.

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
- Prior Telegram transport milestone 07ca8bd passed Linux CI 45182147485 (core/container).
