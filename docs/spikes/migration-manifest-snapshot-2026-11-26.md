# Migration manifest collision snapshot (2026-11-26)

This is a read-only snapshot of explicitly named working trees, not a selected migration plan. The companion `fixtures/migration-manifest-collision-snapshot-2026-11-26.json` is intentionally invalid: it repeats version 040 to demonstrate that the checker rejects the currently observed collisions. Do not apply it as an ordered manifest.

## Concise integration handoff

**Verified from Git working-tree files:** the integrated F3 tree is schema39 with 036–039; five sibling worktrees contain different provisional migration040 files, each with matching filename prefix and `PRAGMA user_version=40`; F4 schedules also contain policy041/PRAGMA41; the webhook branch has its own 036–038 history with matching PRAGMAs. This proves file-level collision and version agreement only.

**Unknown:** no SQLite database was inspected. It is unknown whether any durable database was opened on a branch carrying one of these migration shapes; `user_version` alone does not identify that lineage.

**Prerequisite to begin integration:** obtain owner approval for one unique ordered migration manifest based on F3 schema39, and an operator answer on whether branch-opened durable databases exist. If any may exist, stop before applying the new loader: preserve an online backup and establish the complete schema fingerprint/approved compatibility path. Unknown or mixed lineage must fail closed. This handoff selects no order and authorizes no database conversion.

## Inputs observed (read-only refresh, 2026-11-26)

The following refs and working-tree migration files were inspected by explicit path. `SCHEMA_VERSION` comes from each worktree's `crates/store/src/lib.rs`. Dirty-path counts are status counts only; no sibling diff was inspected. The migration checker reads only the explicit migration directories and the supplied JSON fixture. No database contents were read, and no checkout was modified.

| Label | Worktree / branch | Exact HEAD | `SCHEMA_VERSION` | Git status |
|---|---|---|---:|---|
| `f3_base` | `/private/tmp/botbook-f3-integration`, `codex/f3-integration` | `4f0d5170824c9f47fa38c0d0aad6c43dbac1362f` | 39 | clean |
| `f2_ledger` | `/private/tmp/botbook-f2-runner-lease-ledger`, `codex/f2-runner-lease-ledger` | `d63611d0058207b3b4c2f6c00eddee5f2374887c` | 40 | clean |
| `f4_schedule` | `/private/tmp/botbook-f4-scheduled-task-trigger`, `codex/f4-scheduled-task-trigger` | `7659cc757ca4d98232d18ee5c9c7d70209dd8f01` | 41 | dirty (21 paths) |
| `f4_webhook` | `/private/tmp/botbook-f4-webhook-intake-rebuild`, `codex/f4-webhook-intake-rebuild` | `a3c53a3786856f55eab08a00fd3ff4282b35dba6` | 38 | dirty (1 path) |
| `f4_mailbox` | `/private/tmp/botbook-f4-mailbox-rule-contract`, `codex/f4-mailbox-rule-contract` | `4f0d5170824c9f47fa38c0d0aad6c43dbac1362f` | 40 | dirty (15 paths) |
| `f5_node_pin` | `/private/tmp/botbook-f5-node-cert-fingerprint`, `codex/f5-node-cert-fingerprint` | `4f0d5170824c9f47fa38c0d0aad6c43dbac1362f` | 40 | dirty (20 paths) |
| `f5_remote_desktop` | `/private/tmp/botbook-f5-remote-desktop-session`, `codex/f5-remote-desktop-session` | `4f0d5170824c9f47fa38c0d0aad6c43dbac1362f` | 40 | dirty (16 paths) |

### Exact migration filename/PRAGMA inventory

For each row, `filename-prefix=PRAGMA user_version`. Values were read from SQL text; they are not observations about any SQLite database.

| Label | Migrations from 036 onward |
|---|---|
| `f3_base` | `036-agent-result-schema-assignments.sql=36`; `037-chat-questions.sql=37`; `038-lead-delegation.sql=38`; `039-task-chat-question-tools.sql=39` |
| `f2_ledger` | Same integrated `036=36` through `039=39`; `040-runner-lease-ledger.sql=40` |
| `f4_schedule` | Same integrated `036=36` through `039=39`; `040-scheduled-agent-tasks.sql=40`; `041-inefficiency-recommendation-policy.sql=41` |
| `f4_webhook` | `036-chat-questions.sql=36`; `037-task-chat-question-tools.sql=37`; `038-inbound-webhooks.sql=38` |
| `f4_mailbox` | Same integrated `036=36` through `039=39`; local `040-mailbox-rules.sql=40` |
| `f5_node_pin` | Same integrated `036=36` through `039=39`; local `040-approved-node-certificates.sql=40` |
| `f5_remote_desktop` | Same integrated `036=36` through `039=39`; local `040-remote-desktop-session-leases.sql=40` |

### Difference from previous snapshot

No migration filename/PRAGMA mismatch or changed ref was found. The refresh adds exact PRAGMAs, full HEAD SHAs, `SCHEMA_VERSION` values and dirty/clean status counts. It confirms the same five divergent provisional 040 migrations, F4 schedule041 policy and webhook 036–038 lineage conflict. Dirty schema40 migrations in mailbox, node-pin and remote-desktop trees are working-tree files; their HEADs remain at F3 schema39 and do not contain the local migration changes.

## Collision probe

Command (expected exit status 1):

```sh
python3 scripts/check-migration-manifest.py \
  --checkout f3_base=/private/tmp/botbook-f3-integration \
  --checkout f2_ledger=/private/tmp/botbook-f2-runner-lease-ledger \
  --checkout f4_schedule=/private/tmp/botbook-f4-scheduled-task-trigger \
  --checkout f4_webhook=/private/tmp/botbook-f4-webhook-intake-rebuild \
  --checkout f4_mailbox=/private/tmp/botbook-f4-mailbox-rule-contract \
  --checkout f5_node_pin=/private/tmp/botbook-f5-node-cert-fingerprint \
  --checkout f5_remote_desktop=/private/tmp/botbook-f5-remote-desktop-session \
  --manifest docs/spikes/fixtures/migration-manifest-collision-snapshot-2026-11-26.json
```

Observed result: `FAIL: 9 blocking findings; 3 historical warnings.` The warnings identify divergent historical prefixes 036–038 in the supplied snapshots, including the webhook branch's older lineage. The blocking duplicate prefix 040 comprises five different migrations: schedules, runner ledger, mailbox rules, node certificate pins, and remote-desktop leases. The fixture repeats 040 in its proposed list, so the checker also reports duplicate proposed versions and discontinuities. It includes 041 policy only to show the schedule branch's next migration; it does not imply that policy's final number or position.

## Integration implications and limits

The next integration must choose one canonical fresh-main sequence after reviewing all feature branches, port the webhook work onto F3 schema39 rather than carrying its divergent 036–038 history as-is, and assign unique numbers to the five distinct provisional 040 migrations plus later migrations. Then update each migration filename and `PRAGMA user_version`, `SCHEMA_VERSION`, loader, lineage guard, reset fixture, gate selectors and ordered migration tests as one integration change. This snapshot does not prescribe those numbers or prove any deployed database's lineage. Whether any durable database was opened on a divergent branch remains unknown and requires an operator check before startup or renumbering is treated as deployment-safe.

F5 node pins still use **provisional** branch-local migration040/schema40. No live mTLS listener/client, node transport, peer identity enforcement or active-session close path exists. The metadata sub-gate `sh scripts/gate-f5-node-certificates.sh` does not prove network enforcement; `sh scripts/gate-f5.sh` does not exist yet. Required quality commands are `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo deny check`; integration also needs `sh scripts/gate-f3.sh`, `sh scripts/gate-f5-node-certificates.sh`, and a future `sh scripts/gate-f5.sh`. Blockers: canonical order and operator database lineage are unresolved, disk is below the 5 GiB Cargo guard, and transport plus the full phase gate remain unimplemented.

## Pre-renumber safety checklist

### Fresh main-derived database

Use an isolated integration checkout whose common F3 base is the integrated schema39, and derive the final sequence from an owner-approved inventory; do not treat this snapshot's deliberately invalid fixture as that sequence. Before assigning numbers:

1. Inventory every selected migration file, loader entry, `SCHEMA_VERSION`, each SQL `PRAGMA user_version`, current-version lineage fingerprint and reset fixture. Confirm all migrations after the chosen baseline are unique, contiguous and ordered; each filename prefix and PRAGMA agree, and no loader branch silently skips or repeats a migration.
2. Apply the chosen full sequence from the repository baseline in an in-memory SQLite database with foreign keys enabled. Assert final `user_version`, expected F2/F3/F4/F5 tables, columns, indexes and triggers, plus relevant uniqueness/foreign-key constraints.
3. Run the repository reset fixture from its declared seed (currently schema22 in these F3/F5 tests), then reapply the same selected tail and assert the same final schema/catalog and query-critical indexes. Do not substitute this smoke for Rust tests.
4. Create a valid manifest only after the order is agreed. Run the migration checker against all selected checkouts, then run the full ordered SQL smoke and focused migration tests. Update migration filenames/PRAGMAs, `SCHEMA_VERSION`, loader, lineage guard, reset test selector and every phase-gate selector together.

This proves only a clean database created from that selected source sequence. It does not establish any existing `DATA_DIR` database's lineage.

### Unknown persisted `user_version=40` database

Do not infer the schema from `user_version=40` alone or start the new binary against an unknown database. First ask the owner/operator whether any durable database was opened on the colliding branches. If one may exist, stop writers and preserve an online backup using the supported SQLite backup path. On an authorized isolated copy, collect a complete schema catalog fingerprint (tables, columns, indexes and triggers) and compare it with the known branch migration shapes: schedules, F2 runner ledger, F4 mailbox rules, F5 node pins, and F5 remote-desktop leases. Also verify the prerequisite 036–039 lineage; the webhook branch has divergent 036–038 history. Test known complete and partial-application shapes and restart behavior in synthetic databases. If the fingerprint is unknown, mixed, incomplete or ambiguous, fail closed and require an explicit recovery/conversion plan with backup/restore tests. Never automatically drop, rebuild or convert a production database based on this snapshot.

The database check is an operator prerequisite and is not authorized or performed by this read-only task. A branch-opened database is possible; its existence and contents remain unknown.

## Staged verification order after an integration stack is selected

1. Run the manifest checker against the exact selected clean worktrees and an approved valid manifest; run the in-memory full migration and reset/reapply smoke. Resolve all collisions, gaps and fingerprints before running feature gates.
2. Follow the implementation-guide phase order: run `sh scripts/gate-f2.sh` and its required focused selectors. Record any intentional F2 partial-gate exit rather than treating it as schema verification.
3. Run `sh scripts/gate-f3.sh` on the same integrated tree; this validates the common F3 schema and reset path before later phases are considered.
4. Run F4 focused gates in the integrated tree: `sh scripts/gate-f4-schedules.sh`, `sh scripts/gate-f4-inefficiency.sh`, `sh scripts/gate-f4-inefficiency-policy.sh`, `sh scripts/gate-f4-webhook.sh`, and `sh scripts/gate-f4-mailbox.sh`, followed by `sh scripts/gate-f4.sh`. Keep incomplete IMAP/SMTP or other requirements marked NOT DONE / COULD NOT TEST.
5. Run F5 focused gates: `sh scripts/gate-f5-remote-desktop.sh` and `sh scripts/gate-f5-node-certificates.sh`, then the integrated full `sh scripts/gate-f5.sh`. The current node-certificate checkout has no full F5 gate; the remote-desktop sibling's `gate-f5.sh` is not proof for the integrated tree. A future F5 gate must state that metadata checks do not prove network enforcement, until actual node mTLS transport and tests exist.
6. Before any commit, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo deny check`. Run one Cargo build/test job at a time and only after the repository's disk guard is satisfied. Record exact commands, statuses and remaining phase gaps.

No migration order was chosen and no database was accessed for this plan. Current blockers remain owner approval of the unique sequence, operator confirmation/lineage for possible branch-opened databases, disk below 5 GiB for Cargo verification, and absent live node mTLS transport/full integrated F5 gate.

## Verification

The manifest checker returned its expected nonzero result for this deliberately invalid collision fixture. The checker self-test covers synthetic valid order, collisions, mismatched PRAGMA, gaps and adversarial input cases. No Cargo, database, network, TLS, Docker or cleanup was used for this snapshot.
