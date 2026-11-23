# 008 — Durable conversations and frozen untrusted context
Context: F1 needs memory layers 1/2 and profile handoff without losing server-owned history.
Decision: atomically enqueue a task and user message; atomically commit completion and assistant reply. Bind task to profile, summary and revision at enqueue.
Decision: explicit queue sequence, serialized per-session turns; freeze logical history at first claim and reuse it after recovery. Include prior replies but exclude future turns.
Decision: summaries/history are structured untrusted data; no user-supplied message role, no permission changes. Bound content to 32 KiB/20 messages, UTF-8 safe, with truncation indicated.
Consequences: an awaiting-approval turn blocks that session; context is server continuity, not a proof about real model resume. Compaction/skills/provider integration remain later work.
Verification: 25 Rust tests and actual-process restart/handoff/future-exclusion/idempotency/security checks pass; standard dependency/build checks pass.
