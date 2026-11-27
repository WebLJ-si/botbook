# F4 approval-gated agent trigger requests

## Scope

Add the guide's bounded agent-created trigger surface by letting an active collaboration owner request a recurring schedule for its own room and agent. The request remains disabled until an administrator enables it. This is a narrow extension of the already verified scheduled-task system, not a general webhook or mechanical-operation trigger language.

## Safety and persistence

- The fixed tool accepts only an idempotency key, interval, per-hour cap and bounded prompt. It accepts no organization, room, agent, profile, provider or budget-consent fields.
- The store derives room, agent, profile, user and token from the current running task's durable collaboration provenance and rechecks current authority.
- Requests use the existing schedule bounds (60 seconds–30 days, 1–8 runs/hour, at most 64 per organization) and are always inserted disabled with unknown-budget consent false.
- The stable schedule ID is derived from the task and idempotency key. If the process exits after the row/audit commit but before finishing the tool journal, replay returns the same schedule instead of inserting a duplicate. Reusing the key with changed content conflicts.
- Schedule creation and its audit record share an immediate transaction. A failed audit leaves no schedule row. The `scheduled_task.agent_requested` audit target includes both schedule ID and source task ID so administrators can trace the request from the list.
- Only an administrator can enable the request. The enable API accepts an optional explicit `allow_unknown_budget` field; setting it true is valid only with enablement. The model-facing tool cannot grant that consent.

No schema migration is introduced; the request reuses the existing schema040 `scheduled_agent_tasks` record. Existing schedule validation and worker claim-time authorization remain in force.

## Verification status

This worktree is static-only until the parent assigns the exclusive Cargo slot. Added focused store tests for fixed task scope, disabled-by-default behavior, replay after an unjournaled successful insert, same-key/different-content conflict, store-side interval bounds, atomic audit rollback and administrator enablement; API coverage checks role denial and optional enable-field compatibility; endpoint schema coverage checks owner-only visibility, strict arguments and bounds. The daemon regression drives the real task-tool loop across a simulated restart after the request insert but before tool-result journaling, then verifies the scheduler creates exactly one occurrence only after an administrator enables it and the completed result lands in the bound room. `scripts/gate-f4.sh` is extended with store, driver and daemon selectors; `scripts/test-gate-f4.sh` updates its fake-Cargo fixture. Direct rustfmt, shell/fake-Cargo/selector checks and `git diff --check` are pending rerun after this addition. Cargo compile/runtime, Clippy, workspace checks and gate remain COULD NOT TEST until assigned.

## Limits

The request is only for a recurring interval schedule bound to the running task's current profile. It does not let an agent create a webhook, choose another target, grant unknown-quota spending, activate a schedule, or configure a mechanical-operation trigger. F4 remains incomplete; the migration sequence is inherited as schedules040 and is still provisional relative to webhook/mailbox/F5 integration.
