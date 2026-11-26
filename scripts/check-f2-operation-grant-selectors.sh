#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
mode=${1:---check}
source_root=${2:-$repo_root}

usage() {
    cat <<'EOF'
Usage: scripts/check-f2-operation-grant-selectors.sh [--help|--check] [SOURCE_ROOT]

Checks that the operation-grant test functions exist and are explicitly selected
by scripts/gate-f2.sh. --check is static-only and never invokes Cargo. This
contract coverage validates typed Status/Stop signature data only; it does not
wire authorization, transport, broker state, or workload runtime.
EOF
}

check_selectors() {
    core="$source_root/crates/core/src/runner_lease.rs"
    gate="$source_root/scripts/gate-f2.sh"
    selectors='operation_grant_signing_bytes_are_stable_and_domain_separated
operation_grant_checks_exact_status_stop_scope_and_pinned_key
operation_grant_schema_is_strict_and_start_capability_cannot_be_reused'
    missing=0

    for selector in $selectors; do
        if [ ! -f "$core" ] || ! rg -Fq "fn $selector(" "$core"; then
            printf 'MISSING TEST: %s\n' "$selector"
            missing=1
        fi
        if [ ! -f "$gate" ] || ! rg -Fq "cargo test -p botbook-core $selector" "$gate"; then
            printf 'MISSING GATE SELECTOR: %s\n' "$selector"
            missing=1
        fi
    done

    if [ "$missing" -ne 0 ]; then
        printf '%s\n' 'Operation-grant selector check: NOT READY; Cargo was not invoked.' >&2
        return 1
    fi
    printf '%s\n' 'Operation-grant selectors are present (static check only; tests have not run).'
}

case "$mode" in
    --help|-h)
        usage
        ;;
    --check)
        check_selectors
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
