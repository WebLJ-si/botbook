# F4 dashboard refresh events

## Implemented boundary

The API exposes authenticated `GET /v1/orgs/{org}/dashboard/events`. It sends an initial `dashboard.refresh` event and then polls the organization's task-event table every two seconds. A refresh carries only constant `{}` data: no event ID, event kind, task ID, task content, room ID, or tenant-specific counter is sent. The client must fetch its ordinary REST views after invalidation. The route reauthenticates each poll and closes when the token is no longer authorized. At most 64 dashboard streams may be open per API process.

The store uses a server-private global event watermark and a current task-visibility predicate. Guests can be invalidated only by shared non-collaboration tasks; private collaboration tasks are visible only to administrators, organization rooms, or users who currently own an agent profile in that room. Hidden events advance only the private poll cursor and never produce a refresh. No schema migration is needed.

## Verification boundary

`scripts/gate-f4-dashboard-refresh.sh` selects store visibility/watermark coverage, an authenticated SSE API contract test that checks the first event frame has no SSE ID or task sentinel and that a revoked token closes at the next poll, and a 64-stream process-cap/release test. The store case also rejects a principal from another organization. The stream is an invalidation mechanism; it does not expose dashboard records or implement dashboard widgets.

Final branch verification passed: focused dashboard gate; `cargo fmt --all -- --check`; workspace Clippy with `-D warnings`; `cargo test --workspace` (API 54 tests, store 150 tests, and all other unit/integration/doc suites); `cargo deny check` (exit 0 with existing duplicate-version and advisory-ignore allowed-dependent warnings); `scripts/gate-f3.sh` including check-core/process smokes; and the F4 observability gate. The context-compaction design gate's check-only mode passed and correctly continues to report automatic compaction NOT DONE. The full F4 gate does not exist.

## Remaining work

The guide's dashboard/widget schemas, widget library/templates, dashboard agent, and full F4 gate remain NOT DONE. No frontend is included, consistent with the project scope. Multi-process stream limits, load behavior, and browser reconnect behavior have not been measured. The two-second polling interval and 64-connection process cap are conservative implementation defaults, not product-owner tuning.
