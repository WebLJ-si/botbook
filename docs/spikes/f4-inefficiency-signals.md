# F4 observe-only inefficiency signal extension

Status: implementation and required checks passed in an isolated feature branch. Focused selectors, workspace fmt, Clippy, workspace tests/doc tests, cargo-deny, the inefficiency sub-gate and inherited F3 gate/process smokes all pass. This extends the existing admin-only report. It does not implement automated actions or claim the full F4 detector is complete.

## Signal added

`near_duplicate_input` groups tasks whose normalized, adjacent two-word shingles have at least 80% Jaccard similarity. Inputs require four or more whitespace-delimited tokens. Normalization and comparison happen in memory only. The existing database query reads at most 200 recent tasks from the seven-day window and only materializes inputs of at most 2 KiB. Pairwise work is capped at 19,900 task pairs; a 2 KiB input can contain at most 1,023 word bigrams. Groups return only a count and up to eight task IDs, subject to the existing ten-signal cap. Exact repeated inputs remain separately fingerprinted using the existing ephemeral keyed HMAC.

The 80% threshold and four-token minimum are provisional engineering heuristics with no labeled corpus or operator validation. They are recorded as an open owner question in `docs/QUESTIONS.md`. Similarity edges form connected components, so a reported group can include endpoints that are connected through another similar task and are not themselves pairwise above threshold.

## Additional signal: reciprocal completed bus activity

The follow-on `ping_pong` signal inspects no prompt, room-message, bus-request, or bus-response content. It samples at most 200 completed bus requests from the last seven days using a partial `(created_at DESC,id DESC)` index. Each included record must join to sender and recipient tasks whose current agent IDs match the stored bus identities; the sender task must also have a same-room `collaboration_dispatch` and immutable `collaboration_message_owners` record. Only the in-memory tuple `(room, sender agent, recipient agent, sender task, recipient task)` participates in grouping.

The provisional threshold is at least two completed calls in each direction between the same unordered pair of agents in one room, with at least two distinct sender tasks per direction and at least four sender tasks and four recipient tasks overall. The existing F3 rule allowing at most one bus request per sender task remains the preventive control; this report only observes repeated cycles spanning different tasks. It does not require strict timestamp alternation, and it is not evidence that the work was semantically unproductive. The sample cap can omit older requests; the report exposes both the number sampled and a truncation flag. The threshold and time-ordering choice are open in `docs/QUESTIONS.md` and must not drive automated warn/correct/pause/stop behavior.

## Safety and coverage

- The API remains admin-only and tenant-local.
- No raw input, normalized text, shingle, or fingerprint is persisted or serialized.
- Report generation does not add audit events, alter tasks, or run warn/correct/pause/stop actions.
- Tests use a synthetic mock-profile agent and fixture prompts, confirm a near-duplicate signal, verify response redaction, and assert queued state and audit chain are unchanged.
- Synthetic alternating-agent coverage verifies the reciprocal signal across four distinct sender and recipient tasks, no content leakage, unchanged task states/audit chain, and use of the recent-completed index. A one-call-each-direction control verifies the threshold does not flag a single reciprocal pair.
- The focused selector gate has help/check-only modes and a fake-Cargo test. Run `scripts/gate-f4-inefficiency.sh --check-only` for static selector presence. Focused selectors, workspace fmt, Clippy, all workspace/unit/integration/doc tests (147 store tests), cargo-deny, F4 inefficiency gate, and inherited F3 gate/process smokes passed. Cargo was serialized and reused an isolated existing target cache with a temporary local symlink for process smokes; the symlink was removed after the gate.

## Still unresolved

## Additional signal: repeated runs without structured outcome

`no_progress` is a proxy, not a semantic judgment. Within the same bounded seven-day sample of at most 200 recently created tasks, it considers tasks currently marked completed. A task qualifies when at least three `running` events occur among its latest 20 durable events and it has neither a structured result submission nor an artifact transfer as sender or recipient. The report emits a group only when at least two qualifying tasks share the same agent. The response includes the content-free `basis=repeated_runs_without_structured_outcome` code so clients can explain which metadata caused the observation.

The scan performs at most 200 × 20 event-row reads, backed by the existing `(task_id,id)` `events_task` index. Result submission existence uses its task-ID primary key; artifact transfer existence uses task-ID indexes. The no-progress calculation never selects event data, task output, result JSON, artifact hash, or task text. It causes no task/audit mutation and no warn/correct/pause/stop action. The separate descriptive `usage_outcomes` section reads only bounded attempt metadata; migration046 adds `(task_id,sequence DESC)` for task-first access. It reports complete measured usage and explicit result/artifact presence proxies but does not label “poor progress” or compute a ratio. See the [usage-to-progress design spike](f4-usage-to-progress.md). The 3-of-20 and two-task thresholds are provisional Q14 assumptions. No signal can distinguish unrecorded free-text progress from no useful progress.

## Still unresolved

There is no reviewed semantic measure of progress or owner-approved threshold for these heuristics. Usage-to-progress, threshold calibration, and graded actions remain NOT DONE. Do not infer outcomes from prompt similarity or apply task-changing behavior. Ping-pong and no-progress remain provisional metadata observations.
