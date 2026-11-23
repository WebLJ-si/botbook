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
- [ ] Password auth, hashed scoped tokens and audit chain verification.
- [ ] REST, SSE and generated OpenAPI.
- [ ] AgentDriver, Claude/Codex profiles, mock driver.
- [ ] Fail-closed sandbox abstraction.
- [ ] Channel abstraction; optional Telegram reference.
- [ ] Daemon, configuration, initial owner/org/profile setup and serverctl.
- [ ] Durable task queue, approvals, events, sessions, lead agent and mechanical operations.
- [ ] Docker/Compose, PUID/PGID, healthcheck, TrueNAS notes, CI and API docs.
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
Core milestone: `cargo test --workspace`: 8 tests passed. API, daemon and remaining F1 features are not yet complete. Spike verdict details are in docs/spikes/SUMMARY.md.
