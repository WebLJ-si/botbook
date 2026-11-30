#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

echo 'F5 node-certificate sub-gate: node-pin metadata selectors only; this is not a full F5 phase gate.'
echo 'UNIFIED STACK: node migration053 and artifact054 within schema57.'
echo 'NOT DONE: production mTLS daemon listener wiring; deployed database lineage is not inferred.'
echo 'PARTIAL: loopback mTLS and task-bound artifact handoff are verified in tests; no production listener is wired.'
echo 'COULD NOT TEST: supported-host deployment, production peer lifecycle, or revocation-driven active transfer closure.'
if [ "${1:-}" = "--help" ]; then
    echo 'Usage: sh scripts/gate-f5-node-certificates.sh [--help|--check-selectors]'
    echo 'The selector check verifies seven test names, the F5 migration-lineage checker/self-test, and current unified schema and deployed-lineage wording; it does not validate deployed database lineage.'
    echo 'Normal mode runs seven focused Cargo tests; it does not complete F5.'
    exit 0
fi
require_source() {
    label="$1"
    pattern="$2"
    shift 2
    if ! grep -Fq "$pattern" "$@"; then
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
        schema42_requires_approved_node_certificate_fingerprint \
        node_certificate_routes_are_admin_only_revisioned_and_audited; do
        grep -Fq "$selector" crates/store/src/node_certificates.rs crates/store/src/lib.rs crates/api/src/node_certificates.rs || {
            echo "missing focused-test selector: $selector" >&2
            exit 1
        }
    done
    python3 scripts/check-f5-node-migration-lineage.py
    python3 scripts/check-f5-node-migration-lineage.py --self-test
    require_source 'store schema version 57' 'SCHEMA_VERSION: i64 = 57' crates/store/src/lib.rs
    require_source 'schema53 fingerprint guard' 'approved_node_certificates_state' crates/store/src/lib.rs
    require_source 'migration053 table' 'CREATE TABLE approved_node_certificates' crates/store/migrations/053-approved-node-certificates.sql
    require_source 'migration053 user_version' 'PRAGMA user_version=53' crates/store/migrations/053-approved-node-certificates.sql
    require_source 'migration053 reset fixture' 'DROP INDEX approved_node_certificates_state; DROP TABLE approved_node_certificates' crates/store/src/routes.rs
    require_source 'migration22-to-current test and gate selector' 'migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables' crates/store/src/routes.rs scripts/gate-f3.sh
    require_source 'unified schema57 current documentation' 'Current unified schema: `SCHEMA_VERSION=57`' docs/spikes/f5-node-certificate-fingerprint.md
    require_source 'deployed database lineage remains explicit' 'Deployed database lineage is not inferred' docs/spikes/f5-node-certificate-fingerprint.md
    echo 'PASS: all seven focused selectors are present.'
    echo 'PASS: unified schema57/migration053–054/reset preflight passed; deployed database lineage is not inferred.'
}
case "${1:-}" in
    --check-selectors-internal)
        check_selectors
        exit 0
        ;;
    --check-selectors|--check-only)
        check_selectors
        if [ "${BOTBOOK_F5_NODE_GATE_META_TEST:-0}" != 1 ]; then
            sh scripts/test-gate-f5-node-certificates.sh
        fi
        exit 0
        ;;
    ""|--run)
        check_selectors
        ;;
    *)
        printf 'Unknown option: %s\n' "$1" >&2
        exit 2
        ;;
esac
cargo test -p botbook-store enrollment_rotation_and_revocation_are_admin_only_revisioned_and_audited
cargo test -p botbook-store pin_rotation_revocation_fails_closed_for_stale_revision_and_scope
cargo test -p botbook-store fingerprint_format_and_current_admin_are_revalidated
cargo test -p botbook-store audit_failure_rolls_back_enrollment_rotation_and_revocation
cargo test -p botbook-store certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin
cargo test -p botbook-store schema42_requires_approved_node_certificate_fingerprint
cargo test -p botbook-api node_certificate_routes_are_admin_only_revisioned_and_audited

echo 'PASS: node certificate pin metadata selectors passed; the TLS limitations above remain.'
