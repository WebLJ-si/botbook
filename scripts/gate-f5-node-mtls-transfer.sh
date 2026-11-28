#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-node-mtls-transfer.sh [--help|--check-only|--run]

--check-only verifies source selectors and migration disclaimers without Cargo.
--run executes the focused daemon and store tests; it does not complete F5.
EOF
}

check_only() {
    cd "$ROOT"
    for selector in \
        node_transfer_uses_mutual_tls_and_checks_sha256_before_accepting_payload \
        node_transport_rejects_untrusted_ca \
        node_transport_rejects_server_name_mismatch \
        node_transport_rejects_revoked_peer_pin \
        node_transport_rejects_a_trusted_but_unpinned_certificate \
        node_transport_rejects_mismatched_peer_identity \
        node_transport_rejects_non_loopback_addresses \
        node_transfer_rejects_oversize_before_payload_allocation \
        node_transfer_rejects_truncated_payload_and_checksum_mismatch \
        node_transfer_rejects_trailing_bytes_without_exposing_payload \
        configured_transfer_timeout_closes_a_stalled_tls_peer; do
        grep -Fq "$selector" crates/daemon/src/node_transport.rs || {
            echo "missing focused daemon test selector: $selector" >&2
            return 1
        }
    done
    grep -Fq 'node_certificate_lookup_returns_the_current_organization_scoped_pin' \
        crates/store/src/node_certificates.rs || {
        echo 'missing current node-pin lookup test selector' >&2
        return 1
    }
    grep -Fq 'SCHEMA_VERSION: i64 = 43' crates/store/src/lib.rs
    grep -Eq 'SCHEMA_VERSION` set to `43`|043-remote-artifact-handoff\.sql' \
        docs/spikes/f5-node-mtls-transfer.md
    grep -Fq 'loopback' docs/spikes/f5-node-mtls-transfer.md
    echo 'PASS: twelve focused selectors and branch-local migration/loopback disclaimers are present.'
}

case "${1:-}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-only)
        check_only
        echo 'Cargo and Rust tests were not run.'
        ;;
    --run)
        check_only
        cd "$ROOT"
        cargo test -p botbook-daemon node_transfer_uses_mutual_tls_and_checks_sha256_before_accepting_payload
        cargo test -p botbook-daemon node_transport_rejects_untrusted_ca
        cargo test -p botbook-daemon node_transport_rejects_server_name_mismatch
        cargo test -p botbook-daemon node_transport_rejects_revoked_peer_pin
        cargo test -p botbook-daemon node_transport_rejects_a_trusted_but_unpinned_certificate
        cargo test -p botbook-daemon node_transport_rejects_mismatched_peer_identity
        cargo test -p botbook-daemon node_transport_rejects_non_loopback_addresses
        cargo test -p botbook-daemon node_transfer_rejects_oversize_before_payload_allocation
        cargo test -p botbook-daemon node_transfer_rejects_truncated_payload_and_checksum_mismatch
        cargo test -p botbook-daemon node_transfer_rejects_trailing_bytes_without_exposing_payload
        cargo test -p botbook-daemon configured_transfer_timeout_closes_a_stalled_tls_peer
        cargo test -p botbook-store node_certificate_lookup_returns_the_current_organization_scoped_pin
        ;;
    '')
        usage >&2
        exit 2
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
