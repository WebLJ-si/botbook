# F4 gate composition and acceptance matrix

This note composes the focused gates available on the gate-composition branch plus bounded script CLI and versioned agent-skills slices. It does not claim that every F4 feature branch is integrated or that F4 is complete. `scripts/gate-f4.sh --check-only` validates selector and status-marker presence without Cargo. The full gate runs the present focused tests and `scripts/check-core.sh`, then exits nonzero to preserve unresolved phase status.

## Gate-to-guide matrix

| Guide area | Available evidence in this gate | Remaining blocker / status |
|---|---|---|
| Dashboard refresh and live state | `gate-f4-dashboard-refresh.sh`: store visibility/watermark, authenticated content-free SSE, bounded stream admission and cleanup, poll-boundary authorization. | Refresh invalidation exists; widget schemas, templates, layout/configuration and their role contract are undefined. NOT DONE. |
| Usage and inefficiency signals | `gate-f4-inefficiency.sh`: bounded observe-only repeated-input, ping-pong, no-progress, outcome, planner and admin-visibility selectors. | Threshold calibration and graded protective actions are absent; weekly suggestion is configured organization token-budget headroom, not provider subscription quota. PARTIAL. |
| Mail intake | `gate-f4-mailbox.sh`: metadata, receipts, parser bounds, io-imap preflight, loopback TLS fixture, and injected worker lifecycle selectors. | Production connector/reconciler and end-to-end local IMAP delivery are not composed here; full MIME, SMTP, operator connection policy and live compatibility remain NOT DONE / COULD NOT TEST. |
| Process observability | `gate-f4-observability.sh`: authenticated fixed-cardinality process metrics. | Daemon health/saturation and deployment/exporter lifecycle are not covered by these selectors. PARTIAL. |
| Context compaction | Design-only check for bounded session context and unresolved policy packet. | Automatic summarization, trigger/authority, provenance and replay behavior have no implementation selectors; Q19 remains open. NOT DONE. |
| Script CLI and agent skills | `gate-f4-script-cli.sh` covers strict bounded task/event queries and UTF-8-safe output caps. `gate-f4-agent-skills.sh` covers admin-only revisioned libraries, immutable creator-scoped snapshots, core enqueue, collaboration/bus/mail dispatch provenance and migration 22→47. | Script CLI is local read-only polling, not task dispatch. Skills remain untrusted stored/snapshotted data and are not injected into provider prompts. Cross-branch schedules/webhooks/triggers/MCP/bounded loops remain NOT DONE; broader F4 automation is incomplete. |
| Backup, retention and erasure | No full-server backup/restore, rotation, or general erasure selector is composed. | Policy and implementation are unresolved, including DATA_DIR artifacts, WAL/backups and audit-chain handling. NOT DONE. |
| Logs and operational lifecycle | Existing source contains a separate initial structured-log slice, but this aggregate does not select its gate. | Rotation, retention, filtering, collector integration and complete lifecycle/health semantics remain partial. |

## Scope and limits

Agent skills add prospective migration 047 on this schema 046-based branch; it is not reconciled with all sibling lineages or private deployments. No owner policy is selected for script CLI or skill trust. F4 branch migrations are provisional and must be reconciled before a combined migration chain is claimed. The gate's check-only mode is not Rust verification. The full gate's final nonzero status is intentional while rows above remain unresolved.

Full F4 status remains NOT DONE.
