# F4 signed webhook task result flow

## Scope

This slice checks the full deterministic server path for a signed inbound event: bounded raw request, HMAC and freshness validation, replay idempotency, fixed organization/room/agent binding, durable queued task, deterministic mock completion, persisted task output, and the result message in the configured room. No production listener, external provider, or task-creating payload field is added.

## Existing behavior traced

`crates/api/src/webhooks.rs::receive` reads the exact bounded request bytes and delegates to the organization store. `OrgStore::accept_inbound_webhook` verifies the endpoint is enabled and still bound to its creator's active admin token, checks current room/agent execution authority, verifies the timestamp and HMAC before JSON parsing, then enforces event replay and rate limits. A valid event is handled in one SQLite immediate transaction: raw event digest/body digest, untrusted room message, frozen single-agent task/route, collaboration dispatch and owner, task provenance, audit row, and initial task event commit together. The payload schema accepts only a bounded `text`; it cannot choose the organization, room, agent, command, or execution type.

The daemon claims the persisted task and runs the configured `AgentDriver`. On completion, `complete_collaboration_task` revalidates current task authority and atomically stores task output, posts the agent result as a reply to the trigger message in the same room, records usage/audit, and appends answer/completed events. A route snapshot configured for approval remains awaiting approval until an authorized owner approves it.

## Added deterministic coverage

- Store: exact raw-body and timestamp HMAC binding (including valid JSON with different raw bytes), future/stale timestamp rejection, oversize rejection before side effects, rate-limit boundary, exact replay after the limit, changed-body conflict without side effects, disable/revocation and transaction rollback across task/message/owner/event/audit/replay rows.
- API: bad signature rejection before parsing, a valid signed event returning stable task/message IDs on replay with fixed destination and durable queued task, cross-organization denial, and transport body-limit rejection.
- Daemon: a valid signed event is accepted once, replay returns the same task, a deterministic fixture driver completes the task, and the task output plus room reply remain after reopening/recovery.
- Focused selector script: `scripts/gate-f4-webhook.sh`.

## Verification status and limits

On 2026-11-27, the focused webhook gate passed all 10 store/API/daemon selectors. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`, `sh scripts/gate-f4-webhook.sh --check-selectors`, `sh scripts/test-gate-f4-webhook.sh`, shell syntax checks, and `git diff --check` passed. Cargo deny emitted existing duplicate-lock and unmatched-license warnings; advisories, bans, licenses, and sources passed. `sh scripts/gate-f3.sh` passed its selected tests and check-core/process smokes, then exited 1 because the inherited report still marks F3 delegation, complete result workflow, and other requirements NOT DONE. There is no combined `scripts/gate-f4.sh` on this branch, so F4 remains NOT DONE. The existing webhook migration `038-inbound-webhooks.sql` remains provisional on its schema37 base and needs renumbering with the final F3/F4 migration stack. This slice does not provide provider-specific payload dialects, a public production listener, network exposure, production task worker startup wiring, or the entire F4 phase gate.
