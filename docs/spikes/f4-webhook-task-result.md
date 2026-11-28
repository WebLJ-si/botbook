# F4 signed webhook task result flow

## Scope

This slice checks the full deterministic server path for a signed inbound event: bounded raw request, HMAC and freshness validation, replay idempotency, fixed organization/room/agent binding, durable queued task, deterministic mock completion, persisted task output, and the result message in the configured room. No production listener, external provider, or task-creating payload field is added.

## Existing behavior traced

`crates/api/src/webhooks.rs::receive` reads the exact bounded request bytes, takes one of eight process-local ingress permits and delegates to the organization store. `OrgStore::accept_inbound_webhook` verifies the endpoint is enabled and still bound to its creator's active admin token, checks current room/agent execution authority, verifies the timestamp and HMAC before JSON parsing, then enforces event replay and rate limits. HMAC-SHA256 covers the protocol label, organization ID, webhook ID, exact timestamp, event ID, and exact raw body. A valid event is handled in one SQLite immediate transaction: raw event digest/body digest, untrusted room message, frozen single-agent task/route, skill snapshot, collaboration dispatch and owner, task provenance with webhook revision, audit row, and initial task event commit together. The payload schema accepts only a bounded `text`; it cannot choose the organization, room, agent, command, or execution type.

The daemon claims the persisted task and runs the configured `AgentDriver`. On completion, `complete_collaboration_task` revalidates current task authority and atomically stores task output, posts the agent result as a reply to the trigger message in the same room, records usage/audit, and appends answer/completed events. A route snapshot configured for approval remains awaiting approval until an authorized owner approves it. The accepted webhook revision is checked for execution and completion; disable/re-enable invalidates older tasks.

## Added deterministic coverage

- Store: exact raw-body and timestamp HMAC binding (including valid JSON with different raw bytes), future/stale timestamp rejection, oversize rejection before side effects, rate-limit boundary, exact replay after the limit, changed-body conflict without side effects, disable/revocation and transaction rollback across task/message/owner/event/audit/replay rows.
- API: bad signature rejection before parsing, a valid signed event returning stable task/message IDs on replay with the fixed destination and durable queued task, cross-organization denial with no task in the other organization, transport rejection of a body over 32 KiB, and an eight-slot ingress admission bound.
- Daemon: a valid signed event is accepted once, replay returns the same task, a deterministic fixture driver completes the task, and the task output plus room reply remain after reopening/recovery.
- Focused selector script: `scripts/gate-f4-webhook.sh`.

## Verification status and limits

The source webhook slice passed its own focused and workspace verification on its original integrated-F3 branch. This feature port is being composed prospectively as migration049 after the current isolated schedule/skills schema048; this number and final migration order remain provisional until all F4 branches are coordinated. No tests/builds/Cargo/gates have been run for the current port. The current branch adds the daemon result/restart regression, revision-bound execution, combined migration reset/fingerprint and aggregate gate wiring. The daemon remains loopback-only; production TLS/listener deployment, provider-specific payload formats, webhook event retention/cleanup, generic or agent-authored webhook definitions, and a full F4 phase gate remain NOT DONE / COULD NOT TEST.
