# F4 observe-only inefficiency signal extension

Status: implemented in an isolated feature branch; focused tests, workspace fmt, and Clippy pass; workspace tests were interrupted by the 5 GiB disk floor, while cargo-deny and F4/F3 gates remain pending. This extends the existing admin-only report. It does not implement automated actions or claim the full F4 detector is complete.

## Signal added

`near_duplicate_input` groups tasks whose normalized, adjacent two-word shingles have at least 80% Jaccard similarity. Inputs require four or more whitespace-delimited tokens. Normalization and comparison happen in memory only. The existing database query reads at most 200 recent tasks from the seven-day window and only materializes inputs of at most 2 KiB. Pairwise work is capped at 19,900 task pairs; a 2 KiB input can contain at most 1,023 word bigrams. Groups return only a count and up to eight task IDs, subject to the existing ten-signal cap. Exact repeated inputs remain separately fingerprinted using the existing ephemeral keyed HMAC.

The 80% threshold and four-token minimum are provisional engineering heuristics with no labeled corpus or operator validation. They are recorded as an open owner question in `docs/QUESTIONS.md`. Similarity edges form connected components, so a reported group can include endpoints that are connected through another similar task and are not themselves pairwise above threshold.

## Safety and coverage

- The API remains admin-only and tenant-local.
- No raw input, normalized text, shingle, or fingerprint is persisted or serialized.
- Report generation does not add audit events, alter tasks, or run warn/correct/pause/stop actions.
- Tests use a synthetic mock-profile agent and fixture prompts, confirm a near-duplicate signal, verify response redaction, and assert queued state and audit chain are unchanged.
- The focused selector gate has help/check-only modes and a fake-Cargo test. Run `scripts/gate-f4-inefficiency.sh --check-only` for static selector presence. Focused selectors, workspace fmt, and Clippy passed; workspace tests were interrupted after free disk fell below 5 GiB. Cargo-deny and F4/F3 gates remain pending a restored disk floor and reassigned slot.

## Still unresolved

The current task record does not provide a reviewed semantic measure of progress or an operator-approved definition of an agent ping-pong cycle. No-progress, ping-pong, usage-to-progress, threshold calibration, and graded actions remain NOT DONE. Do not infer them from prompt similarity or apply task-changing behavior.
