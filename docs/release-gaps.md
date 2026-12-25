# Release gaps

State on 2026-12-25, from `docs/implementation-guide.md` and the unchecked items in `docs/PROGRESS.md`. Checked by reading and grep, not by running the code; other work was changing the code at the time, so re-check before acting. "Local" means it can be built and tested without the owner's accounts or hardware. `docs/nacrt.md` was never supplied, so requirements found only there are not listed.

## Spikes and accounts

| Requirement | State | Evidence | Local? |
|---|---|---|---|
| S1 Claude headless (approvals, MCP, rate limits) | PARTIAL | `docs/spikes/claude-headless.md`, `crates/drivers/src/cli_runner.rs` | No, needs a Claude login |
| S2 Codex headless | PARTIAL | `docs/spikes/codex-headless.md` | No, needs a Codex login |
| S3 sandbox in Docker | FAILED on Docker Desktop | `docs/spikes/sandbox-in-docker.md`; `crates/sandbox/src/linux.rs` | No, needs a Linux host with Landlock ABI6 |
| S4 sibling containers | PARTIAL: the report may predate the desktop and k3s code; neither was tested on real hardware | `crates/drivers/src/desktop_containers.rs`, `k3s_cli_sandbox.rs` | Partly |
| S5 fork or rewrite | DONE (rewrite); upstream build time not measured | `docs/decisions/001-rewrite.md` | Yes |
| S6 crates, S7 SQLite | PARTIAL: extension crates and load tests open | `docs/spikes/crates.md`, `sqlite.md` | Yes |
| GPU spike | COULD NOT TEST | row in `docs/spikes/SUMMARY.md` | No, needs a GPU |
| Real Claude/Codex/Antigravity replies, resume, quota | COULD NOT TEST | `crates/drivers/src/cli_runner.rs` | No, needs logins |
| TrueNAS host run | COULD NOT TEST | `compose.truenas.yaml` | No, needs the NAS |

## F2: accounts, memory, local agents

| Requirement | State | Evidence | Local? |
|---|---|---|---|
| Handoff between profiles with a work summary | PARTIAL: session context survives fallback; no generated handoff summary | `scripts/smoke-quota-fallback.py`, `crates/store/src/routes.rs` | Yes |
| Link filters: login, cost, task requirements | PARTIAL: only usage and hour filters | `crates/core/src/routing.rs` | Yes |
| Cheapest-model default | PARTIAL: `cost_aware` estimate needs configured prices | `crates/store/src/profiles.rs`, `docs/api.md` | Yes |
| Window wake ping | PARTIAL: waits for the configured hour window, sends no provider ping | `crates/daemon/src/routing.rs` `next_window_wake_at` | Partly, real quota needs a login |
| Budgets per agent and organization | PARTIAL: observe only, not enforced | `crates/core/src/budgets.rs` | Yes |
| Login-expiry alert | NOT DONE | no alert worker or route | Partly |
| User preferences in agent context | PARTIAL: stored, no driver reads `requester_preferences` | `crates/store/src/preferences.rs`, `collaboration.rs` | Yes |
| Local model install, GPU, power caps | PARTIAL: install exists; GPU block commented out; no power cap | `crates/drivers/src/local_models.rs`, `compose.local-models.yaml` | Partly, GPU needs hardware |
| Runner lease broker (bot containers) | NOT DONE: data contract only | `crates/core/src/runner_lease.rs` | Partly |

## F3: collaboration

The bus, structured results, one owner per message, delegation, departments, artifacts, chat questions and collections have production code.

| Requirement | State | Evidence | Local? |
|---|---|---|---|
| Stop a ping-pong loop | PARTIAL: dispatch is bounded per message; detection does not stop anything | `crates/store/src/inefficiency.rs` | Yes |
| Native CLI/ACP access to the question tool | COULD NOT TEST | `docs/PROGRESS.md` | No, needs logins |

## F4: automation

| Requirement | State | Evidence | Local? |
|---|---|---|---|
| MCP server | PARTIAL: stdio, two read-only tools | `crates/daemon/src/mcp_stdio.rs` | Yes |
| Context compaction | NOT DONE | design gate only: `scripts/gate-f4-context-compaction-design.sh` | Yes |
| Mechanical operations with triggers | PARTIAL: three operations, no trigger catalog | `crates/drivers/src/mechanical.rs` | Yes |
| Usage planner | PARTIAL: token-budget headroom only, no subscription quota | `crates/core/src/budgets.rs` | Partly |
| Repeated agent loops until a condition | NOT DONE: only call and dispatch limits | `docs/PROGRESS.md` | Yes |
| IMAP intake | NOT DONE: worker module has no caller in the daemon | `crates/daemon/src/mailbox_worker.rs` | Partly, live test needs a mailbox |
| IMAP IDLE, full MIME | NOT DONE | no IDLE command | Partly |
| Mail pre-filter rules | PARTIAL: mailbox binding rules, no content filter | `crates/core/src/mail.rs` | Yes |
| SMTP send with approval | NOT DONE | no SMTP code | Partly |
| Full-server backup and restore | PARTIAL: weekly database backup; no `vault.key`, profiles or restore | `crates/store/src/auto_backup.rs` | Yes |
| Retention and GDPR erasure | PARTIAL: session expiry; no erasure (owner excluded GDPR for personal use) | `crates/store/src/sessions.rs` `expire_sessions` | Yes |
| Health, readiness, observability | PARTIAL: `/livez`, `/health`, `/metrics`; no readiness probe | `crates/api/src/lib.rs`, `metrics.rs` | Yes |
| Graded inefficiency actions | NOT DONE: observe only | `crates/core/src/inefficiency.rs` | Yes |
| Widget library and templates | PARTIAL: dashboard and refresh events, no template library | `crates/api/src/dashboard.rs` | Yes |

## F5: extensions

| Requirement | State | Evidence | Local? |
|---|---|---|---|
| Discord | PARTIAL: ingress returns 501; no delivery | `crates/api/src/discord_interactions.rs` | Partly, live test needs an app |
| Slack | PARTIAL: message formatter only | `crates/channels/src/slack_rich.rs` | Partly |
| Rich blocks on clients | PARTIAL: validated and stored; no sandboxed custom element renderer | `crates/core/src/rich_blocks.rs` | Yes |
| Browser automation, computer use | NOT DONE | no code | Partly |
| Remote desktop sessions | PARTIAL: approvals and grants; no session stream, clipboard or file grants. Docker desktops in the web app are a separate feature | `crates/core/src/remote_desktop.rs` | Partly |
| Remote node over mutual TLS | PARTIAL: transfer code, no daemon listener | `crates/daemon/src/node_transport.rs` | Partly, deployment needs two hosts |
| Composio | NOT DONE: policy only, disabled by owner decision | `crates/core/src/composio.rs` | No, needs an account |
| Plugins, Letta calls from running agents | PARTIAL: records and links only | `crates/store/src/plugins.rs`, `letta.rs` | Plugins yes; Letta needs a server for a live test |
| Telegram with a real bot | COULD NOT TEST | `docs/channels.md` | No, needs a bot token |

## Release

| Requirement | State | Local? |
|---|---|---|
| License, `LICENSE` file, Cargo and image metadata | NOT DONE, owner has not chosen | No |
| Third-party notices | PARTIAL: one notice in `third-party-notices/` | Yes |
| Version bump, tag, GitHub release, versioned image | NOT DONE (version 0.1.0) | Needs the owner's go-ahead |
| `docs/FINAL.md` | NOT DONE | Yes |
