#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

echo 'F5 node-certificate sub-gate: node-pin metadata selectors only; this is not a full F5 phase gate.'
echo 'PROVISIONAL: branch-local migrations040–041/schema41 only; no globally integrated schema order is claimed.'
echo 'NOT DONE: integrated migration renumbering/loader/lineage guard and reset fixture for the final stack are pending.'
echo 'PARTIAL: a separate branch verifies loopback mTLS and task-bound artifact handoff; no production listener is wired.'
echo 'COULD NOT TEST: supported-host deployment, production peer lifecycle, or revocation-driven active transfer closure.'
if [ "${1:-}" = "--help" ]; then
    echo 'Usage: sh scripts/gate-f5-node-certificates.sh [--help|--check-selectors]'
    echo 'The selector check verifies seven test names, this branch local-lineage checker/self-test, and provisional wording; it does not validate sibling migrations.'
    echo 'Normal mode runs seven focused Cargo tests; it does not complete F5.'
    exit 0
fi
require_source() {
    label="$1"
    pattern="$2"
    shift 2
    if ! rg -q "$pattern" "$@"; then
        echo "missing schema/migration preflight expectation: $label" >&2
        exit 1
    fi
}
check_selectors() {
    for selector in \
        enrollment_rotation_and_revocation_are_admin_only_revisioned_and_audited \
        pin_rotation_revocation_fails_closed_for_stale_revision_and_scope \
        fingerprint_format_and_current_admin_are_revalidated \
        audit_failure_rolls_back_enrollment_rotation_and_revocation \
        certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin \
        schema40_requires_approved_node_certificate_fingerprint \
        node_certificate_routes_are_admin_only_revisioned_and_audited; do
        rg -q "$selector" crates/store/src/node_certificates.rs crates/store/src/lib.rs crates/api/src/node_certificates.rs || {
            echo "missing focused-test selector: $selector" >&2
            exit 1
        }
    done
    python3 scripts/check-f5-node-migration-lineage.py
    python3 scripts/check-f5-node-migration-lineage.py --self-test
    require_source 'store schema version 41' 'SCHEMA_VERSION: i64 = 41' crates/store/src/lib.rs
    require_source 'schema40 fingerprint guard' 'approved_node_certificates_state' crates/store/src/lib.rs
    require_source 'migration040 table' 'CREATE TABLE approved_node_certificates' crates/store/migrations/040-approved-node-certificates.sql
    require_source 'migration040 user_version' 'PRAGMA user_version=40' crates/store/migrations/040-approved-node-certificates.sql
    require_source 'migration040 reset fixture' 'DROP INDEX approved_node_certificates_state; DROP TABLE approved_node_certificates' crates/store/src/routes.rs
    require_source 'migration22-to-40 test and gate selector' 'migration_22_to_41_restores_route_indexes_and_all_f3_f5_tables' crates/store/src/routes.rs scripts/gate-f3.sh
    require_source 'migration040/041 are explicitly provisional/local' 'neither migration is globally integrated' docs/spikes/f5-node-certificate-fingerprint.md
    require_source 'final migration number remains unresolved' 'final number is unresolved' docs/spikes/f5-node-certificate-fingerprint.md
    echo 'PASS: all seven focused selectors are present.'
    echo 'PASS: branch-local schema41/migration041/reset preflight passed; sibling migrations remain unchecked.'
}
if [ "${1:-}" = "--check-selectors-internal" ]; then
    check_selectors
    exit 0
fi
if [ "${1:-}" = "--check-selectors" ]; then
    check_selectors
    if [ "${BOTBOOK_F5_NODE_GATE_META_TEST:-0}" != 1 ]; then
        sh scripts/test-gate-f5-node-certificates.sh
    fi
    exit 0
fi
cargo test -p botbook-store enrollment_rotation_and_revocation_are_admin_only_revisioned_and_audited
cargo test -p botbook-store pin_rotation_revocation_fails_closed_for_stale_revision_and_scope
cargo test -p botbook-store fingerprint_format_and_current_admin_are_revalidated
cargo test -p botbook-store audit_failure_rolls_back_enrollment_rotation_and_revocation
cargo test -p botbook-store certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin
cargo test -p botbook-store schema40_requires_approved_node_certificate_fingerprint
cargo test -p botbook-api node_certificate_routes_are_admin_only_revisioned_and_audited

echo 'PASS: node certificate pin metadata selectors passed; the TLS limitations above remain.'
