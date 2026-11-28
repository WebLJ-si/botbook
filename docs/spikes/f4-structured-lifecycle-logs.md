# F4 structured lifecycle logs

## Existing boundary

The daemon already writes durable diagnostic records to SQLite for startup, stop, task failures, panics, and selected worker failures. The process binaries also wrote two static redacted JSON lines for panic and startup/runtime failure. There were no application tracing events, tracing subscriber initialization, or centralized structured logging calls in Rust source. This slice standardizes only process lifecycle events; it does not convert the append-only diagnostic audit into an operational log stream.

## Event contract

`botbook-daemon::lifecycle_log` writes one JSON object per line to stderr for daemon and worker lifecycle boundaries. Components, event names, and outcomes are Rust enums with fixed string mappings. Records contain `kind`, `component`, `event`, `outcome`, a numeric Unix-millisecond timestamp, and an optional numeric duration. Startup duration is included for the daemon only. The emitter does not accept arbitrary strings or `Debug` values, task/org/request IDs, prompt or artifact content, credential material, or provider errors. It serializes before writing and ignores stderr write errors so logging cannot fail a request or daemon transition.

Logged boundaries are daemon startup/shutdown/failure/panic and HTTP/task/channel/collaboration/diagnostic component start, stop, and unexpected exit. Existing protected database diagnostics remain separate. The implementation adds no dependency, persistent schema, log queue, network exporter, or configurable retention.

## Verification and limits

Focused unit tests assert the exact bounded record key set and demonstrate that worker failure records contain no dynamic error, tenant, task, prompt, or credential fields. The focused gate is `scripts/gate-f4-structured-logs.sh`; both selectors passed. `cargo fmt --all -- --check`, workspace Clippy with `-D warnings`, workspace tests/doc tests, `cargo deny check`, the metrics, inefficiency and mailbox sub-gates, and inherited `scripts/gate-f3.sh` including process smokes passed on the same source tree. Cargo deny exited zero with existing duplicate-version, unmatched-license and advisory-ignore warnings.

This is a first safe structured lifecycle signal, not a complete logging system. It is best-effort stderr output with no rotation/retention, level/filter configuration, request/task correlation, per-task lifecycle records, collector integration, or operational redaction review at deployment. The component and event allowlists are deliberately small; add fields only through an explicit privacy/cardinality review.
