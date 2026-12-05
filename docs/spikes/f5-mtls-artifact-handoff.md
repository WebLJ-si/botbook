# F5 same-organization mTLS artifact handoff

## Current checkout — 2026-11-30

Unified schema: these migrations are part of every `SCHEMA_VERSION` from 54 on. Node pins use `053-approved-node-certificates.sql` (`PRAGMA user_version=53`), and remote artifact grants/receipts use `054-remote-artifact-handoff.sql` (`PRAGMA user_version=54`). The ordered loader and lineage guards are shared with the integrated F2/F4 migrations. The historical reset selector remains `migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables`; it reapplies the current loader, including subsequent migrations. Deployed database lineage is not inferred: an operator must retain an online backup and resolve any databases opened on colliding historical branches. Production mTLS listener and active-transfer revocation remain NOT DONE / COULD NOT TEST. Earlier branch-specific schema43 descriptions below are historical evidence, superseded for this checkout.


## Scope and status

This branch adds an isolated, default-off store/transport proof on top of the loopback-only node mTLS frame. It is not wired into daemon startup and opens no listener. On `codex/f5-ready`, Migration043 / schema43 (`043-remote-artifact-handoff.sql`, following `040` rich blocks, `041` remote desktop, `042` node pins) is unified within F5, while remaining separate from the F4/F2 branches outside this branch. No deployed or branch-created database lineage is inferred here.

## Authorization and wire contract

The source calls `OrgStore::read_artifact_for_task` for its currently running task before it constructs a frame. The receiver accepts only an immutable destination grant explicitly created by an administrator in the receiving organization store. The grant binds one random transfer ID, source node/task, destination node/task, destination task agent/creator/token provenance, content SHA-256 and size, and the revisions of both currently approved node pins. A task ID or authenticated TLS peer alone never creates a grant.

The inner `BBAR` v1 envelope is 141 bytes before content: fixed-width transfer, organization, source/destination node, and source/destination task UUIDs; the artifact SHA-256; and the declared artifact byte count. The enclosing mTLS frame remains at most1MiB, so artifact bytes are capped at1,048,435. The decoder validates the declared bound and exact remaining length, then hashes the borrowed payload before it can reach storage. No profile, home, credential or arbitrary filesystem path is transferred.

Before storing, the receiver checks the authenticated peer's registered identity against the envelope; destination identity and organization; exact unconsumed admin grant; running destination task provenance; unchanged source/destination pin revisions and approved states; declared digest and size; and one-time transfer ID. Receipt insertion and metadata audit share an immediate SQLite transaction. The immutable receipt makes replay/conflicting transfer IDs fail closed. Blob bytes are content-addressed and private; audit records IDs, digest and size metadata only, never content.

The storage test checks deny without a grant, exact grant binding, bounded receipt, task-scoped read after receipt, and replay denial. Daemon envelope tests check identity round-trip, exact length, oversize declaration and digest mismatch. Existing node mTLS tests separately cover loopback, trust roots, current certificate pins, truncation, trailing bytes, timeout and frame limits.

## Static verification and limitations

`sh scripts/gate-f5-mtls-artifact-handoff.sh --check-only` checks the focused selectors and source/documentation invariants without invoking Cargo. Cargo verification is pending an explicit exclusive slot. Do not claim these tests pass until run.

The handoff is not operationally enabled: there is no production listener, remote-node enrollment workflow, daemon call site, node address policy, lifecycle supervisor, or revocation-to-active-transfer closure. The receiving administrator grant currently has no API route or expiry policy; grant creation is an internal store operation. Q14 still owns listener direction/network path, CA/key provisioning and rotation, identity-to-node registration policy, and active transfer/session revocation behavior. On `codex/f5-ready`, store migration043 and schema43 are unified within the F5 stack (`040..043`) while remaining separate from F4/F2 branches; see Q13 before any cross-phase integration or durable database migration.
