#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
STORE_TESTS="$ROOT/crates/store/src/remote_desktop.rs"
API_TESTS="$ROOT/crates/api/src/remote_desktop.rs"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-remote-desktop.sh [--help|--check-selectors|--run]

Focused preflight/sub-gate for remote-desktop approval metadata only.
--check-selectors verifies source test names without invoking Cargo.
--run checks for at least 2 GiB free, then runs only the named package tests.
This is not the F5 phase gate and does not establish node or transport readiness.
EOF
}

check_selectors() {
    [ -f "$STORE_TESTS" ] || { echo "missing store tests: $STORE_TESTS" >&2; return 1; }
    [ -f "$API_TESTS" ] || { echo "missing API tests: $API_TESTS" >&2; return 1; }
    for selector in \
        default_deny_requires_approved_node_and_operator_session_approval \
        control_requires_a_separate_scoped_grant_and_revocation_is_immediate \
        all_session_operations_revalidate_requester_task_provenance \
        expiry_and_node_revocation_fail_closed_without_claiming_transport_closure \
        role_bounds_lifetime_and_audit_failure_roll_back_writes \
        current_session_lookup_hides_foreign_requester
    do
        if ! grep -Eq "fn[[:space:]]+$selector([[:space:]]*\()" "$STORE_TESTS"; then
            echo "missing store test selector: $selector" >&2
            return 1
        fi
    done
    if ! grep -Eq 'fn[[:space:]]+node_and_session_api_enforces_org_roles_default_deny_and_separate_control_grant([[:space:]]*\()' "$API_TESTS"; then
        echo "missing API test selector: node_and_session_api_enforces_org_roles_default_deny_and_separate_control_grant" >&2
        return 1
    fi
    echo "selector preflight passed: 6 store tests and 1 API matrix test are present (no Cargo tests run)"
}

case "${1:---invalid}" in
    --help|-h)
        usage
        ;;
    --check-selectors)
        check_selectors
        ;;
    --run)
        check_selectors
        available_kb=$(df -Pk "$ROOT" | awk 'NR==2 {print $4}')
        case "$available_kb" in
            ''|*[!0-9]*) echo "could not determine free disk space" >&2; exit 1 ;;
        esac
        if [ "$available_kb" -lt 2097152 ]; then
            echo "need at least 2 GiB free for focused Cargo tests; found ${available_kb} KiB" >&2
            exit 1
        fi
        cd "$ROOT"
        cargo test -p botbook-store default_deny_requires_approved_node_and_operator_session_approval
        cargo test -p botbook-store control_requires_a_separate_scoped_grant_and_revocation_is_immediate
        cargo test -p botbook-store all_session_operations_revalidate_requester_task_provenance
        cargo test -p botbook-store expiry_and_node_revocation_fail_closed_without_claiming_transport_closure
        cargo test -p botbook-store role_bounds_lifetime_and_audit_failure_roll_back_writes
        cargo test -p botbook-store current_session_lookup_hides_foreign_requester
        cargo test -p botbook-api node_and_session_api_enforces_org_roles_default_deny_and_separate_control_grant
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
