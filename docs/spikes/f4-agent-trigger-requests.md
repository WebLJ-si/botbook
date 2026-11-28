# F4 approval-gated agent trigger requests

## Scope

Add the guide's bounded agent-created trigger surface by letting an active collaboration-owner task running under a current administrator token request a recurring schedule for its own room and agent. The request remains disabled until an administrator enables it. This is a narrow extension of the already verified scheduled-task system, not a general webhook or mechanical-operation trigger language.

## Safety and persistence

- The fixed tool accepts only an idempotency key, interval, per-hour cap and bounded prompt. It accepts no organization, room, agent, profile, provider or budget-consent fields.
- The store derives room, agent, profile, user and token from the current running task's durable collaboration provenance and rechecks current authority.
- Requests use the existing schedule bounds (60 seconds–30 days, 1–8 runs/hour, at most 64 per organization) and are always inserted disabled with unknown-budget consent false.
- The stable schedule ID is derived from the task and idempotency key. If the process exits after the row/audit commit but before finishing the tool journal, replay returns the same schedule instead of inserting a duplicate. Reusing the key with changed content conflicts.
- Schedule creation and its audit record share an immediate transaction. A failed audit leaves no schedule row. The `scheduled_task.agent_requested` audit target includes both schedule ID and source task ID so administrators can trace the request from the list.
- Each dispatched occurrence captures the current schedule authorization revision. Disabling advances that revision; re-enabling cannot revive a running occurrence from the earlier revision, so a stale completion is rejected before a room reply is committed. The daemon's normal terminal-error path then fails the task rather than publishing stale work.
- Only an administrator can enable the request. The enable API accepts an optional explicit `allow_unknown_budget` field; setting it true is valid only with enablement. The model-facing tool cannot grant that consent.

The scheduler uses the existing scheduled-task data model. On the skills integration chain, schedule tables and indexes are assigned prospective migration048 after skills migration047 and the mailbox chain through046. `PRAGMA user_version`, loader order, the v22 reset fixture and version-48 lineage fingerprint are updated together. This fresh-main-derived sequence is not a guarantee for private/deployed databases; their persisted lineage is unknown.

## Verification status

This integration worktree is in the coding-only window; phase verification is deferred. It includes store tests for default-off schedule creation, bounded dispatch, creator-token revocation, replay-safe agent requests, same-key/different-content conflict, interval limits, audit rollback, admin consent, and disable/re-enable revocation of already-running occurrence authority; API tests for admin-only enablement; a fixed endpoint-tool schema test; and daemon coverage for restart replay and delayed firing until explicit admin enable. A schedule dispatch test also verifies that the created task contains the immutable skill snapshot and revision selected at dispatch. `scripts/gate-f4-schedules.sh` selects store, API, driver, and daemon tests and is included in the F4 aggregate. No test/build/Cargo/gate command was run for this hardening slice; only direct rustfmt, shell syntax and diff checks are permitted. Rust compile/runtime, Clippy, workspace checks and phase gates remain pending the phase verification batch.

## Limits

The request is only for a recurring interval schedule bound to the running task's current profile. It does not let an agent create a webhook, choose another target, grant unknown-quota spending, activate a schedule, or configure a mechanical-operation trigger. F4 remains incomplete; migration048 is provisional relative to other F4 branches and unknown persisted database lineages.
