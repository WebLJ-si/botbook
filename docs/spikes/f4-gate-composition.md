# F4 gate composition and acceptance matrix

This note composes the focused gates available on the dashboard-refresh branch. It does not claim that every F4 feature branch is integrated or that F4 is complete. `scripts/gate-f4.sh --check-only` validates selector and status-marker presence without Cargo. The full gate runs the present focused tests and `scripts/check-core.sh`, then exits nonzero to preserve unresolved phase status.

## Gate-to-guide matrix

| Guide area | Available evidence in this gate | Remaining blocker / status |
|---|---|---|
| Dashboard refresh and live state | `gate-f4-dashboard-refresh.sh`: store visibility/watermark, authenticated content-free SSE, bounded stream admission and cleanup, poll-boundary authorization. | Refresh invalidation exists; widget schemas, templates, layout/configuration and their role contract are undefined. NOT DONE. |
| Usage and inefficiency signals | `gate-f4-inefficiency.sh`: bounded observe-only repeated-input, ping-pong, no-progress, outcome, planner and admin-visibility selectors. | Threshold calibration and graded protective actions are absent; weekly suggestion is configured organization token-budget headroom, not provider subscription quota. PARTIAL. |
| Mail intake | `gate-f4-mailbox.sh`: metadata, receipts, parser bounds, io-imap preflight, loopback TLS fixture, and injected worker lifecycle selectors. | Production connector/reconciler and end-to-end local IMAP delivery are not composed here; full MIME, SMTP, operator connection policy and live compatibility remain NOT DONE / COULD NOT TEST. |
| Process observability | `gate-f4-observability.sh`: authenticated fixed-cardinality process metrics. | Daemon health/saturation and deployment/exporter lifecycle are not covered by these selectors. PARTIAL. |
| Context compaction | Design-only check for bounded session context and unresolved policy packet. | Automatic summarization, trigger/authority, provenance and replay behavior have no implementation selectors; Q19 remains open. NOT DONE. |
| Schedules, webhooks, triggers, MCP/scripts and bounded loops | No corresponding focused selector is composed by this branch. | Cross-branch integration and end-to-end durable task/result behavior remain NOT DONE; do not infer completion from separate branch reports. |
| Backup, retention and erasure | No full-server backup/restore, rotation, or general erasure selector is composed. | Policy and implementation are unresolved, including DATA_DIR artifacts, WAL/backups and audit-chain handling. NOT DONE. |
| Logs and operational lifecycle | Existing source contains a separate initial structured-log slice, but this aggregate does not select its gate. | Rotation, retention, filtering, collector integration and complete lifecycle/health semantics remain partial. |

## Scope and limits

No schema migration or product policy is introduced by this gate-composition slice. F4 branch migrations are provisional and must be reconciled before a combined migration chain is claimed. The gate's check-only mode is not Rust verification. The full gate's final nonzero status is intentional while rows above remain unresolved.

Full F4 status remains NOT DONE.
