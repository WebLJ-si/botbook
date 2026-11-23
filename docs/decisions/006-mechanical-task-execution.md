# 006 — Typed mechanical operations and durable failures
Context: F1 needs scripted non-LLM operations and a failed driver must not kill the daemon.
Decision: persist a typed execution specification in each task; initial operations are SHA-256, JSON validation and literal top-level JSON selection.
Decision: retain approval/idempotency/role/audit policy for these jobs. Include execution in idempotency; migrate old jobs to mock.
Decision: commit driver errors as stable failed task/event/audit rows; keep storage failures fatal.
Consequences: no arbitrary script/shell interface or business logic introduced. Session/context/profile bindings remain independent future work.
Verification: 21 Rust tests, actual-process successful hash and failed JSON task while daemon remains healthy; standard checks passed.
