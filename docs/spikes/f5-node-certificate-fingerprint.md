# F5 approved-node certificate fingerprint pin

## Scope

This slice stores an organization-local mapping from an opaque node UUID to one approved SHA-256 certificate fingerprint. The fingerprint is exactly 32 digest bytes encoded as 64 lowercase hexadecimal characters, computed over supplied certificate DER. Admin-only enrollment, optimistic-revision rotation and revocation are audited in the same SQLite transaction as the pin update. A revoked node ID remains reserved; it cannot be silently re-enrolled. A pure helper checks bounded canonical outer DER SEQUENCE framing and hashes the bytes against a previously loaded approved pin, with expected organization/node ID checks; callers must source the pin from the intended organization store. The helper does **not** parse/validate X.509 internals or establish peer identity. Tests include a fixed synthetic digest vector, mismatch, malformed/empty DER framing, malformed pin, revoked/wrong-scope pins, and rotation revision conflict. The lifecycle test exercises pin A match → rotation to B → old-pin mismatch/current-pin match → stale-revision conflict → B revoked and inactive. The hash comparison is ordinary equality; the digest is public metadata and no constant-time/timing-resistance claim is made.

The metadata schema has no independent `expires_at` field or administrative pin TTL; `updated_at` is not an expiry. Until a transport and policy are selected, this slice cannot test expiration. A future TLS adapter must validate certificate validity through the chosen standard certificate-verification path as well as compare the current pin; any separate administrative pin TTL requires an explicit policy and schema change. Do not infer certificate expiration from the SHA-256 digest.

The API and DTO on the original metadata slice describe approval metadata only. No certificate/private key, PEM, challenge, node listener or active session is exposed by this branch. A stored fingerprint does not authenticate a node and must not authorize remote desktop or file transfer until a future mutually authenticated transport verifies the live peer certificate against the current organization/node pin on every connection and handles rotation/revocation safely.

## Persistence and migration

`040-approved-node-certificates.sql` remains the provisional node-pin migration inherited from the base. This branch adds provisional `041-remote-artifact-handoff.sql`, `SCHEMA_VERSION=41`, its loader entry and schema41 fingerprint; neither migration is globally integrated. It collides with other branches' provisional migration040 files. Read-only checkout inventory found:

- F4 schedules: `040-scheduled-agent-tasks.sql`; F4 inefficiency policy uses041 and collides with inbound webhooks041.
- F4 webhook intake rebuild: checked-in provisional038 on a schema37 base; its smoke applied a temporary migration040 only in-memory after schema39.
- F5 remote-desktop metadata: `040-remote-desktop-session-leases.sql` on schema39.
- F2 runner lease ledger: `040-runner-lease-ledger.sql` on schema39.

Neighboring branch notes are inconsistent about the final order. An older F4/F5 note puts remote desktop at042; newer F4/F2 notes propose schedules040 → webhook041 → mail042 → remote desktop043 → F2 ledger044 → other F5 migration045 → inefficiency policy046. That is evidence of a candidate plan, not an approved canonical stack; this node-pin migration's final number is unresolved.

Before integration, inventory every migration and choose one ordered stack; do not infer deployment history from Git. Then atomically update migration filenames/content and `PRAGMA user_version`, `SCHEMA_VERSION`, loader `include_str!` order, current-version fingerprint guard, reset/drop-and-reapply fixture, gate selectors and ordered SQL smoke to the resulting final version. The final lineage guard must identify every colliding pre-integration `user_version=40` shape before DDL: schedule, remote-desktop metadata, F2 ledger, and this node-pin table. Unknown or ambiguous shapes must fail closed; do not auto-drop/rebuild/convert them. Determine through the owner/operator whether any durable DB was opened on a colliding branch and retain an online backup. The schema40 guard accepts only the inherited node-pin fingerprint; the schema41 guard additionally fingerprints the remote artifact grant/receipt tables. Neither converts sibling schemas. Do not apply this provisional migration globally or claim schema40 integration.

The reset fixture must reverse-drop every feature table/index/trigger in reverse dependency order, reset to its documented seed version (currently22), apply the complete selected stack, and assert final `user_version` plus all F3/F4/F5/F2 tables and required indexes/triggers. The isolated reset selector is now `migration_22_to_41_restores_route_indexes_and_all_f3_f5_tables`; it drops both remote artifact tables and is referenced by the branch F3 gate. Run an in-memory ordered SQL smoke over the full sequence; this smoke cannot establish deployed DB lineage.

## Verification state

Added focused store/API selectors in `scripts/gate-f5-node-certificates.sh`, a branch-local file-consistency checker at `scripts/check-f5-node-migration-lineage.py`, and a fake-Cargo preflight meta-test in `scripts/test-gate-f5-node-certificates.sh`. The checker compares only this checkout's migration filename, SQL pragma, schema version, loader, version40 fingerprint guard, migration22→40 test/gate selector, reset drops/assertions and provisional wording. Its synthetic self-test rejects mismatched version/loader/guard/reset/disclaimer values; it does not synthesize or infer sibling migrations. The fake-Cargo fixture verifies help/status output, selector and schema preflight, missing-selector/migration/disclaimer fail-closed behavior, and that check-only mode never invokes Cargo. This hardening pass adds a store audit-failure rollback test for enrollment/rotation/revocation and API checks for admin/member/reader roles, org isolation, stale revisions and DTO redaction; those Rust tests are not yet run. No Cargo checks, migration execution, full workspace test or F5 phase gate were run in this slice because F4 owns the serialized slot. Static rustfmt, whitespace and shell syntax checks are the only Rust verification. The certificate fingerprint convention should be checked against the selected future TLS stack before a transport is implemented.

## Integration-readiness handoff (2026-11-26)

### Existing metadata slice

- `crates/core/src/node_certificates.rs` defines `ApprovedNodeCertificate` metadata and `Approved`/`Revoked` state.
- `crates/store/src/node_certificates.rs` validates a lowercase 64-hex SHA-256 fingerprint, keeps an org-local node UUID pin, and provides revision-checked admin enrollment, rotation and revocation with transactional audit. `certificate_der_matches_pin` checks bounded outer DER framing, org/node scope, active state and digest equality; it does not parse X.509 or perform TLS.
- `crates/api/src/node_certificates.rs` exposes admin-only POST enroll, PUT rotate and POST revoke routes under `/v1/orgs/{org}/node-certificates`; request DTOs deny unknown fields. No connection/transport consumes these routes yet.
- The current branch-local migration is `040-approved-node-certificates.sql` with `SCHEMA_VERSION=40`; both are provisional. The dated migration snapshot lists five distinct provisional `040` migrations whose filename prefixes agree with `PRAGMA user_version=40`; that agreement does not resolve their collision. No canonical order or installed-database lineage has been selected or established; whether any durable database was opened on a colliding branch remains unknown.

### Integration steps (order intentionally unselected)

1. Use the integrated F3 schema39 as the common base. Inventory all F2/F4/F5 migrations and agree on one unique sequential order before editing. Port the older webhook branch's changes onto the integrated F3 lineage; do not carry its divergent 036–038 history into the integrated tree.
2. After the order is agreed, rename the node-pin migration to its assigned version and update its `PRAGMA user_version`, store `SCHEMA_VERSION`, loader include/threshold, current-schema fingerprint guard, migration reset/drop/reapply fixture, and both gate selectors. The existing `schema40_requires_approved_node_certificate_fingerprint` and `migration_22_to_40_restores_route_indexes_and_all_f3_f5_tables` selectors must follow the final schema version. Update the F5 branch-local lineage checker to validate that final local shape. Run the manifest checker over every selected integration checkout, then an in-memory full ordered migration smoke. Neither proves deployment lineage.
3. Before a migrated service is used, determine whether any durable database was opened on one of the colliding branches. Require an operator lineage/fingerprint decision and a safe online backup; unknown or ambiguous lineage remains fail-closed, with no automatic rebuild or conversion.

### Current selectors and required checks

The seven focused selectors in `scripts/gate-f5-node-certificates.sh` are:

- Store: `enrollment_rotation_and_revocation_are_admin_only_revisioned_and_audited`
- Store: `pin_rotation_revocation_fails_closed_for_stale_revision_and_scope`
- Store: `fingerprint_format_and_current_admin_are_revalidated`
- Store: `audit_failure_rolls_back_enrollment_rotation_and_revocation`
- Store: `certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin`
- Store: `schema40_requires_approved_node_certificate_fingerprint` (rename/update after migration integration)
- API: `node_certificate_routes_are_admin_only_revisioned_and_audited`

The reset selector is `migration_22_to_40_restores_route_indexes_and_all_f3_f5_tables` in the store route tests, `scripts/gate-f3.sh`, and the local lineage checker. Rename it when the final integrated schema version is selected. The current `scripts/gate-f5-node-certificates.sh` is a metadata sub-gate only and proves no network enforcement. This branch has no `scripts/gate-f5.sh` full phase gate yet. On 2026-11-27, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (141 store tests plus workspace doc tests), `cargo deny check`, `sh scripts/gate-f3.sh`, and `sh scripts/gate-f5-node-certificates.sh` passed. The legacy reset fixtures now drop the provisional certificate table and assert schema40. The canonical integrated migration order and operator DB-lineage check remain unresolved; live mTLS transport is not implemented, and no full F5 phase gate exists.

### Transport work required before pins enforce connections

`docs/implementation-guide.md` calls for a node agent opening an outbound mutually authenticated connection. The current server has no remote-node TLS listener/acceptor, node agent/client, connection registry or session close path; existing reqwest clients are unrelated trust domains. Before transport code, confirm the server/node certificate roles, trust roots, node key provisioning and trusted mapping from a verified peer to one organization/node. Then implement a dedicated mTLS boundary that preserves normal certificate-chain and handshake-signature validation, and for any server-initiated mode also hostname validation, before applying the leaf DER pin. Resolve the current pin and revision from trusted server state, fail closed on wrong scope/missing/revoked/stale pins, and do not process application payload before identity is established. Rotation/revocation must persist close intent for active connections and gate each operation on current pin revision; restart must require a fresh handshake. Add deterministic local certificate/transport fixtures for valid chain+identity+pin, bad chain/name/pin, wrong tenant/node, stale rotation, revoke-during-session and restart. Until then, live peer identity, TLS handshake, remote desktop and active-session revocation remain **NOT DONE / COULD NOT TEST**.
