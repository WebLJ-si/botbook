# F4 full-server backup, retention and erasure contract

## Requirement and current boundary

The implementation guide calls for full-server backups, retention and deletion while the application also keeps a hash-chained append-only audit log. This packet records repository evidence and the policy decisions needed before implementing destructive retention. It changes no behavior, opens no database, and does not make a legal-compliance determination.

## Verified repository behavior

- `serverctl backup` creates a random-named backup of the primary organization database beneath `DATA_DIR` by calling rusqlite's SQLite online backup API. `OrgStore::backup` writes mode `0600` on Unix and runs `PRAGMA integrity_check`; the store test verifies a consistent database snapshot while a writer is active. This is one database backup, not a full-server backup or an automatic retention system.
- `DATA_DIR` also holds `organization.json`, `vault.key`, the `vault-key.required` sentinel, per-profile home/config/workspace directories, and `diagnostics/events.sqlite` plus its WAL sidecars. None are included by the current `serverctl backup` path. Encrypted database secrets require the original application key for restore; there is no application-key rekey or whole-server restore workflow.
- The organization database uses WAL. Prompts, task outputs, session messages, collaboration messages, artifacts, provider usage, and security provenance are persisted in SQLite tables. Encrypted secrets coexist with other ordinary database content. A per-database online snapshot does not create one atomic point-in-time image of every organization, diagnostics, profile directories, metadata and key.
- The `audit` table stores `(seq, actor, action, target, previous_hash, hash)`. `verify_audit` requires a contiguous sequence beginning at 1 and recomputes every link from an empty initial hash. The verifier detects row/link changes but there is no external signed checkpoint, so the chain alone is not evidence against privileged tail truncation or a fully rewritten database.
- Several provenance tables intentionally reject row updates or deletes, including bus requests, artifact transfers, task-question provenance and mailbox message sources. Foreign keys connect user/task/session/message records. A generic cascade or delete endpoint could conflict with these invariants or remove records needed to explain later events.
- Diagnostics have an existing, separate bound: 14 days, at most 10,000 events, with an additional cap on non-error events. This is local diagnostic-store behavior, not a policy for organization data, audit, profile files, or backups. Lifecycle stderr logs have no application-managed rotation/retention.
- No backup-list, backup-delete, retention-policy, restore, subject-erasure or audit-redaction endpoint/command was found. `serverctl backup` accumulates a new random-named file on each call unless an operator removes it manually.

## Erasure and retention implications

1. A SQL `DELETE` does not establish physical erasure. SQLite may leave deleted bytes in free pages; WAL frames and backups may hold prior versions. A vacuum/secure-delete policy addresses parts of a database file, not separate copies, filesystem snapshots, exported backups, profile files, or key copies. See SQLite's `lang_vacuum.md`, `pragma.md` (`secure_delete`), and `wal.md` guidance in the offline library.
2. Deleting or rewriting audit rows breaks the current `verify_audit` sequence/hash invariant. A retention design must choose an auditable checkpoint/segment format or a documented exception; do not silently trim the chain or claim that hashing alone solves erasure.
3. Destroying the single shared `vault.key` would make all secrets encrypted under it unavailable, across organizations and purposes, while leaving non-encrypted content readable. It is not a selective subject-erasure mechanism. Any cryptographic-erasure design needs a scoped key hierarchy, ciphertext coverage inventory, backup-key lifecycle and recovery procedure first.
4. A deletion request cannot mean that every backup instantly loses a row under the current snapshot model. A restore can reintroduce previously deleted data unless backup expiry, restore-time tombstones, or an equivalent approved process is defined. External storage snapshots and operator copies are outside the current repository's control.
5. Full-server backup needs a consistency boundary across multiple SQLite databases and ordinary files. Copying live SQLite files/WALs with a filesystem copy is prohibited by the project rule; use SQLite online backups for databases and a coordinated daemon lifecycle/manifest protocol for the remaining files. The key must be recoverable but protected separately from the backup payload.

## Owner and legal-policy choices before implementation

- Data categories, purpose/retention duration, legal holds, and which security/audit evidence must survive account or content deletion.
- Erasure scope and authorization: account, task, session, room message, artifact, or whole organization; proof/request process; treatment of shared content and cross-agent provenance.
- Whether append-only audit stays immutable, receives redacted/pseudonymous targets, or moves to checkpointed segments; who can verify the checkpoint and where the external trust anchor lives.
- Backup destination, encryption/key custody, offline/offsite copies, manifest, rotation count/age/size, retention expiry, deletion evidence, and restore verification/drill cadence.
- Restore behavior after a prior erasure: how deletion markers are retained and replayed, how long backups may reintroduce the data, and how operator-managed snapshots are handled.
- Whether application-managed expiration should include WAL checkpoint/vacuum work, and what downtime, disk headroom, and recovery objectives are acceptable. Do not promise forensic erasure from SQLite or external storage until measured on the selected filesystem and backup target.

## Minimum future acceptance

- A full-server backup contains a manifest and all required databases/files, uses online backup per SQLite database, captures matching schema/version and protected key material, and never stores plaintext secrets in logs or metadata.
- A restore drill into a fresh temporary `DATA_DIR` verifies every database's integrity and audit chain, can decrypt a test secret only when the matching protected key is supplied, and confirms profiles and organization metadata are present.
- Retention discovery/listing is bounded, reports age/count/size without database contents, and dry-run output exactly predicts a deletion before any prune action.
- Approved expiry/erasure tests cover relational references, immutable provenance, hash-chain/checkpoint consequences, WAL and backup copies, restore-time replay, idempotent retries, and audit of the erasure operation. No action runs without an explicit approved policy and current administrative authority.

## Source references

- Repository: `crates/daemon/src/serverctl.rs`, `crates/store/src/lib.rs::OrgStore::backup` and `verify_audit`, `crates/store/src/keystore.rs`, `crates/store/src/diagnostics.rs`, migrations 001, 013, 031, 032, 039 and 043; `docs/api.md` storage and backup text.
- SQLite source guidance reviewed from the offline library: `Programming/SQL/SQLite Docs/backup.md` (online backup snapshot), `lang_vacuum.md` (deleted content and vacuum), `pragma.md` (`secure_delete`), and `wal.md` (WAL/checkpoint sidecar behavior). Treat this as SQLite guidance; project-specific backup/restore behavior remains untested beyond the existing online single-database snapshot test.

No schema migration, pruning implementation, backup deletion, database read, key operation, or restore was performed. Full-server backup, retention and erasure remain NOT DONE pending policy and implementation.

The no-Cargo source/policy preflight is `scripts/gate-f4-backup-retention-design.sh`; it validates source and unresolved Q21 markers only and is not a phase gate.
