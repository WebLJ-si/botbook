# S7 — SQLite (PARTIAL)
Commands: `cargo test -p botbook-store`; `cargo test --workspace`.
Observed: four store tests pass, including WAL mode, two isolated organizations, revoked/expired tokens, restart recovery, idempotency, approvals, audit tampering and online backup with a concurrent writer thread. Backup uses rusqlite::backup::Backup, not a live-file copy; integrity_check succeeds.
Verdict: PARTIAL. Functional tests pass; throughput/practical scale limits and deterministic sustained-write backup stress remain unmeasured.
Plan effect: one SQLite WAL database per organization, versioned SQL migration, transactional queue/audit/events. No exactly-once execution claim; recovered running tasks may be retried.
Sources: https://www.sqlite.org/backup.html ; https://docs.rs/rusqlite/0.43.0/rusqlite/backup/struct.Backup.html
