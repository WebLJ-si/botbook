#!/bin/sh
set -eu
ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-mtls-artifact-handoff.sh [--help|--check-only|--run]

--check-only checks source selectors, bounded envelope and provisional migration docs without Cargo.
--run executes the focused store, daemon-envelope and schema reset tests; this is not a full F5 gate.
EOF
}

check_only() {
    cd "$ROOT"
    for selector in \
        remote_artifact_requires_exact_admin_grant_current_pins_and_single_receipt \
        remote_artifact_envelope_binds_identity_size_and_digest \
        remote_artifact_envelope_rejects_declared_size_and_digest_mismatch \
        remote_artifact_envelope_rejects_cross_org_and_mismatched_node_binding \
        schema41_requires_remote_artifact_grant_and_receipt_fingerprints \
        migration_22_to_41_restores_route_indexes_and_all_f3_f5_tables; do
        grep -Fq "$selector" crates/store/src/artifacts.rs crates/store/src/routes.rs crates/store/src/lib.rs crates/daemon/src/node_transport.rs || {
            echo "missing focused artifact-handoff selector: $selector" >&2
            return 1
        }
    done
    grep -Fq 'SCHEMA_VERSION: i64 = 41' crates/store/src/lib.rs
    grep -Fq 'PRAGMA user_version=41' crates/store/migrations/041-remote-artifact-handoff.sql
    grep -Fq 'read_artifact_for_task(actor, source_task_id, sha256)' crates/daemon/src/node_transport.rs
    grep -Fq 'receive_remote_artifact_for_task' crates/daemon/src/node_transport.rs
    grep -Eq 'not a globally integrated order|provisional.*schema41|schema41.*provisional' docs/spikes/f5-mtls-artifact-handoff.md
    grep -Fq 'Q14 still owns' docs/spikes/f5-mtls-artifact-handoff.md
    echo 'PASS: six focused selectors, source read authorization, destination receipt path and provisional migration/Q14 disclaimers are present.'
}

case "${1:-}" in
    --help|-h) usage ;;
    --check-only) check_only; echo 'Cargo and Rust tests were not run.' ;;
    --run)
        check_only
        cd "$ROOT"
        cargo test -p botbook-store remote_artifact_requires_exact_admin_grant_current_pins_and_single_receipt
        cargo test -p botbook-daemon remote_artifact_envelope_binds_identity_size_and_digest
        cargo test -p botbook-daemon remote_artifact_envelope_rejects_declared_size_and_digest_mismatch
        cargo test -p botbook-daemon remote_artifact_envelope_rejects_cross_org_and_mismatched_node_binding
        cargo test -p botbook-store schema41_requires_remote_artifact_grant_and_receipt_fingerprints
        cargo test -p botbook-store migration_22_to_41_restores_route_indexes_and_all_f3_f5_tables
        ;;
    *) usage >&2; exit 2 ;;
esac
