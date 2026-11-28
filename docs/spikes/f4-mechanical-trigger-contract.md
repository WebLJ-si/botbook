# F4 mechanical operation triggers

## Current behavior

F1 already has a fixed typed `MechanicalOperation` enum (`Sha256`, `JsonValidate`, `JsonSelect`) and a deterministic driver that accepts at most 32 KiB of text. It exposes no shell, filesystem, network, model, or caller-selected executable. Task creation persists a typed `Execution::Mechanical` value and uses the regular durable queue/approval/audit path.

F4 asks for a library of mechanical operations with triggers and for agents to create bounded triggers. The current schedule request tool can request only a fixed-interval agent task; administrators must explicitly enable it. It cannot create a mechanical-operation trigger. Webhook endpoints are administrator-created and fixed to one room/agent; event payloads can supply only untrusted text and cannot select an operation. No operation registry, per-operation argument schema/version, trigger-to-operation binding, or mechanical result publication path was found.

## Safe boundary

Keep the existing three pure operations. Do not interpret an operation name, argument, script, path, URL, or executable from task text or webhook content. Do not allow a model-generated trigger to enable itself or directly invoke an external side effect. The F4 schedule/webhook paths do not imply permission to broaden those triggers to mechanical operations.

## Q24 owner decisions

Before adding triggerable mechanical work, decide:

1. Which named operations are in the first catalog, and whether catalogs are built-in or organization-configurable. Each operation needs a fixed versioned schema, input/output limits, resource budget, and a reviewed side-effect classification.
2. Which trigger sources can bind to an operation: explicit human task, fixed schedule, signed webhook, or agent request. Agent requests should remain proposals until a human/admin enables them unless a separate narrowly scoped consent policy is chosen.
3. Which roles can create, approve, enable, disable, and inspect each trigger, and whether approval applies to trigger activation, every operation run, or external side effects.
4. How idempotency, overlapping schedules, retries, cancellation, revocation, audit, and result delivery behave for each operation. Defaults should remain off and bounded.

## Acceptance after policy

Tests should prove the closed enum/schema rejects unknown operations and caller-supplied command/path fields; disabled triggers never run; current trigger revision and actor authority are checked before side effects; duplicate events do not duplicate work; retry/restart preserves exactly-once intent; output and resources stay bounded; and all writes are audited. No schema migration is justified until the catalog, trigger authority, and lifecycle are selected.

No source behavior or migration was changed by this contract. Triggerable mechanical operations remain NOT DONE pending Q24.
