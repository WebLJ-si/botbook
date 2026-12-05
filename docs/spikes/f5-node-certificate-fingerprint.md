# F5 approved-node certificate fingerprint pin

## Current checkout — 2026-11-30

Unified schema: these migrations are part of every `SCHEMA_VERSION` from 54 on. Node pins use `053-approved-node-certificates.sql` (`PRAGMA user_version=53`), and remote artifact grants/receipts use `054-remote-artifact-handoff.sql` (`PRAGMA user_version=54`). The ordered loader and lineage guards are shared with the integrated F2/F4 migrations. The historical reset selector remains `migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables`; it reapplies the current loader, including subsequent migrations. Deployed database lineage is not inferred: an operator must retain an online backup and resolve any databases opened on colliding historical branches. Production mTLS listener and active-transfer revocation remain NOT DONE / COULD NOT TEST. Earlier branch-specific schema43 descriptions below are historical evidence, superseded for this checkout.


## Scope

This slice stores an organization-local mapping from an opaque node UUID to one approved SHA-256 certificate fingerprint. The fingerprint is exactly 32 digest bytes encoded as 64 lowercase hexadecimal characters, computed over supplied certificate DER. Admin-only enrollment, optimistic-revision rotation and revocation are audited in the same SQLite transaction as the pin update. A revoked node ID remains reserved; it cannot be silently re-enrolled. A pure helper checks bounded canonical outer DER SEQUENCE framing and hashes the bytes against a previously loaded approved pin, with expected organization/node ID checks; callers must source the pin from the intended organization store. The helper does **not** parse/validate X.509 internals or establish peer identity. Tests include a fixed synthetic digest vector, mismatch, malformed/empty DER framing, malformed pin, revoked/wrong-scope pins, and rotation revision conflict. The lifecycle test exercises pin A match → rotation to B → old-pin mismatch/current-pin match → stale-revision conflict → B revoked and inactive. The hash comparison is ordinary equality; the digest is public metadata and no constant-time/timing-resistance claim is made.

The metadata schema has no independent `expires_at` field or administrative pin TTL; `updated_at` is not an expiry. Until a transport and policy are selected, this slice cannot test expiration. A future TLS adapter must validate certificate validity through the chosen standard certificate-verification path as well as compare the current pin; any separate administrative pin TTL requires an explicit policy and schema change. Do not infer certificate expiration from the SHA-256 digest.

The API and DTO on the original metadata slice describe approval metadata only. No certificate/private key, PEM, challenge, node listener or active session is exposed by this branch. A stored fingerprint does not authenticate a node and must not authorize remote desktop or file transfer until a future mutually authenticated transport verifies the live peer certificate against the current organization/node pin on every connection and handles rotation/revocation safely.

## Persistence and migration

On `codex/f5-ready`, the F5 migrations are unified sequentially on top of the F3 schema39 base as:

- `040-rich-collaboration-message-blocks.sql` (`PRAGMA user_version=40`)
- `041-remote-desktop-session-leases.sql` (`PRAGMA user_version=41`)
- `042-approved-node-certificates.sql` (`PRAGMA user_version=42`)
- `043-remote-artifact-handoff.sql` (`PRAGMA user_version=43`)

`SCHEMA_VERSION=43`, its ordered loader entries, and `validate_migration_lineage` (`36..=43`) unify the F5 branch stack with zero `040` collisions within F5. Note that F4/F2 feature branches remain on separate migration tracks outside `codex/f5-ready` (and have not been merged to `main`), so `validate_migration_lineage` still fails closed on colliding standalone branch shapes (`scheduled_tasks`, unintegrated `040`/`041`, etc.) and any pre-existing durable branch-opened DB still requires an operator lineage decision and online backup before opening. Neither `042` nor `043` is globally integrated across F4/main. Read-only pre-integration checkout inventory also observed:

- F4 schedules: `040-scheduled-agent-tasks.sql`; F4 inefficiency policy uses041 and collides with inbound webhooks041.
- F4 webhook intake rebuild: checked-in provisional038 on a schema37 base; its smoke applied a temporary migration040 only in-memory after schema39.
- Prior standalone F5 branches had provisional `040` (`remote-desktop`, `approved-node-certificates`) and `041` (`remote-artifact-handoff`) on schema39; those are now renumbered to `041`, `042`, `043` on `codex/f5-ready`.
- F2 runner lease ledger: `040-runner-lease-ledger.sql` on schema39.

Before any cross-phase integration with F4/F2 (`main`), inventory every migration across phases and confirm with the owner/operator whether any durable DB was opened on a colliding branch, retaining an online backup. The unified `validate_migration_lineage` guard accepts only the ordered `040` rich-block, `041` remote-desktop, `042` node-pin, and `043` remote-artifact-handoff shapes; unknown or ambiguous shapes fail closed without automatic rebuild or conversion.

The reset fixture reverse-drops every F5/F3/F2 feature table/index/trigger back to seed version `22`, applies the complete ordered stack up to `43`, and asserts final `user_version=43` plus all F3 and F5 tables and required indexes/triggers. The integrated reset selector is `migration_22_to_43_restores_route_indexes_and_all_f3_f5_tables` in `crates/store/src/routes.rs` and `scripts/gate-f3.sh`. Run an in-memory ordered SQL smoke over the full sequence; this smoke cannot establish deployed DB lineage.

## Verification state

Added focused store/API selectors in `scripts/gate-f5-node-certificates.sh`, an F5 node-migration consistency checker at `scripts/check-f5-node-migration-lineage.py`, and a fake-Cargo preflight meta-test in `scripts/test-gate-f5-node-certificates.sh`. The checker compares this checkout's migration filenames (`042-approved-node-certificates.sql`, `043-remote-artifact-handoff.sql`), SQL pragmas, `SCHEMA_VERSION=43`, loader entries, `validate_migration_lineage` guards (`42` and `43`), `migration_22_to_43_restores_route_indexes_and_all_f3_f5_tables` test/gate selector, reset drops/assertions and docs wording. Its synthetic self-test rejects mismatched version/loader/guard/reset/disclaimer values; it does not synthesize or infer unseen sibling migrations. The fake-Cargo fixture verifies help/status output, selector and schema preflight, missing-selector/migration/disclaimer fail-closed behavior, and that check-only mode never invokes Cargo. This hardening pass includes a store audit-failure rollback test for enrollment/rotation/revocation and API checks for admin/member/reader roles, org isolation, stale revisions and DTO redaction. The certificate fingerprint convention should be checked against the selected future TLS stack before a production daemon listener is enabled.

## Integration-readiness handoff (2026-11-28)

### Existing metadata slice

- `crates/core/src/node_certificates.rs` defines `ApprovedNodeCertificate` metadata and `Approved`/`Revoked` state.
- `crates/store/src/node_certificates.rs` validates a lowercase 64-hex SHA-256 fingerprint, keeps an org-local node UUID pin, and provides revision-checked admin enrollment, rotation and revocation with transactional audit. `certificate_der_matches_pin` checks bounded outer DER framing, org/node scope, active state and digest equality; it does not parse X.509 or perform TLS.
- `crates/api/src/node_certificates.rs` exposes admin-only POST enroll, PUT rotate and POST revoke routes under `/v1/orgs/{org}/node-certificates`; request DTOs deny unknown fields. No connection/transport consumes these routes yet.
- On `codex/f5-ready`, the node-pin migration is `042-approved-node-certificates.sql` (`PRAGMA user_version=42`), followed by `043-remote-artifact-handoff.sql` (`PRAGMA user_version=43`) with `SCHEMA_VERSION=43`; neither is globally integrated with separate F4/F2 branches (`main`), and whether any durable database was opened on a colliding standalone branch remains unknown.

### Cross-phase integration notes (for future merge with F4/F2)

1. If integrating F5 with F4 (`schema 49`) or F2 branches later, inventory all F2/F4/F5 migrations and agree on one unique sequential order before editing.
2. Update migration filenames, `PRAGMA user_version`, store `SCHEMA_VERSION`, loader include/threshold, current-schema fingerprint guard, migration reset/drop/reapply fixture, and gate selectors atomically as one stack.
3. Before a migrated service is used, determine whether any durable database was opened on one of the colliding standalone branches. Require an operator lineage/fingerprint decision and a safe online backup; unknown or ambiguous lineage remains fail-closed, with no automatic rebuild or conversion.

### Current selectors and required checks

The seven focused selectors in `scripts/gate-f5-node-certificates.sh` are:

- Store: `enrollment_rotation_and_revocation_are_admin_only_revisioned_and_audited`
- Store: `pin_rotation_revocation_fails_closed_for_stale_revision_and_scope`
- Store: `fingerprint_format_and_current_admin_are_revalidated`
- Store: `audit_failure_rolls_back_enrollment_rotation_and_revocation`
- Store: `certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin`
- Store: `schema42_requires_approved_node_certificate_fingerprint`
- API: `node_certificate_routes_are_admin_only_revisioned_and_audited`

The reset selector is `migration_22_to_43_restores_route_indexes_and_all_f3_f5_tables` in the store route tests, `scripts/gate-f3.sh`, and the F5 node-migration lineage checker. The current `scripts/gate-f5-node-certificates.sh` is a metadata sub-gate only and proves no production network enforcement. Live daemon mTLS listener wiring, key provisioning, remote desktop streaming, and active-session revocation remain **NOT DONE / COULD NOT TEST**.

### Transport work required before pins enforce connections

`docs/implementation-guide.md` calls for a node agent opening an outbound mutually authenticated connection. The current server has no remote-node TLS listener/acceptor, node agent/client, connection registry or session close path; existing reqwest clients are unrelated trust domains. Before transport code, confirm the server/node certificate roles, trust roots, node key provisioning and trusted mapping from a verified peer to one organization/node. Then implement a dedicated mTLS boundary that preserves normal certificate-chain and handshake-signature validation, and for any server-initiated mode also hostname validation, before applying the leaf DER pin. Resolve the current pin and revision from trusted server state, fail closed on wrong scope/missing/revoked/stale pins, and do not process application payload before identity is established. Rotation/revocation must persist close intent for active connections and gate each operation on current pin revision; restart must require a fresh handshake. Add deterministic local certificate/transport fixtures for valid chain+identity+pin, bad chain/name/pin, wrong tenant/node, stale rotation, revoke-during-session and restart. Until then, live peer identity, TLS handshake, remote desktop and active-session revocation remain **NOT DONE / COULD NOT TEST**.
