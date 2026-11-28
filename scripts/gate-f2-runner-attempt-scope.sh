#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
mode=${1:---run}
source_root=${2:-$repo_root}

usage() {
    cat <<'EOF'
Usage: scripts/gate-f2-runner-attempt-scope.sh [--help|--check-selectors|--run] [SOURCE_ROOT]

Checks or runs the focused attempt-bound capability/ledger tests in SOURCE_ROOT.
--check-selectors is static-only and never invokes Cargo. Before --run, plan for
at least 6 GiB free (a safer estimate, not a guarantee), confirm no Cargo build
is active, and never run Cargo in parallel. The script enforces a hard stop below
5 GiB free; it does not promise that 5 GiB is enough. This sub-gate is not the F2
phase gate and does not establish broker authorization, workload cleanup, or runner readiness.
EOF
}

check_selectors() {
    core="$source_root/crates/core/src/runner_lease.rs"
    store="$source_root/crates/store/src/runner_lease_ledger.rs"
    missing=0

    require_text() {
        file=$1
        needle=$2
        label=$3
        if [ ! -f "$file" ] || ! rg -Fq -- "$needle" "$file"; then
            printf 'MISSING: %s (%s)\n' "$label" "$file"
            missing=1
        fi
    }

    require_test() {
        file=$1
        selector=$2
        require_text "$file" "fn $selector(" "$selector"
    }

    require_text "$core" 'botbook-runner-capability-v2\0' 'versioned capability signing domain v2'
    require_text "$core" 'pub attempt_id: Uuid' 'attempt_id capability claim'
    require_test "$core" capability_claim_schema_rejects_unknown_and_duplicate_fields
    require_test "$core" signed_capability_checks_pinned_key_and_rejects_tampering
    require_test "$core" signed_capability_rejects_tampering_for_each_signed_claim
    require_test "$core" signed_capability_debug_redacts_signature_and_claim_identifiers
    require_test "$core" signed_capability_rejects_invalid_times_and_signature_encoding
    require_test "$core" identical_start_replay_after_terminal_state_preserves_that_state
    require_test "$store" start_is_durable_and_exact_replay_returns_original_lease
    require_test "$store" changed_claims_or_reused_jti_conflict
    require_test "$store" scope_and_live_actor_are_revalidated_inside_write
    require_test "$store" transitions_are_audited_cas_bound_and_survive_reopen
    require_test "$store" exact_expiry_replay_persists_expired_state
    require_test "$store" audit_failure_rolls_back_revocation_transition
    require_test "$store" stale_attempt_after_recovery_is_rejected
    require_test "$store" ledger_entry_debug_omits_attempt_and_capability_identifiers

    if [ "$missing" -ne 0 ]; then
        printf '%s\n' 'Attempt-scope preflight: NOT READY; no Cargo command was run.' >&2
        return 1
    fi
    printf '%s\n' 'Attempt-scope selectors: present (static check only; tests have not run).'
}

case "$mode" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-selectors)
        check_selectors
        exit $?
        ;;
    --run)
        check_selectors
        available_kb=$(df -Pk "$source_root" | awk 'NR == 2 {print $4}')
        case "$available_kb" in
            ''|*[!0-9]*) printf '%s\n' 'Cannot determine free space; refusing Cargo.' >&2; exit 1 ;;
        esac
        if [ "$available_kb" -lt 5242880 ]; then
            printf 'Hard stop: need at least 5 GiB free; found %s KiB. Refusing Cargo. Plan for at least 6 GiB; this is not a fit guarantee.\n' "$available_kb" >&2
            exit 1
        fi
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-core capability_claim_schema_rejects_unknown_and_duplicate_fields
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-core signed_capability_checks_pinned_key_and_rejects_tampering
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-core signed_capability_rejects_tampering_for_each_signed_claim
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-core signed_capability_debug_redacts_signature_and_claim_identifiers
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-core signed_capability_rejects_invalid_times_and_signature_encoding
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-core identical_start_replay_after_terminal_state_preserves_that_state
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store start_is_durable_and_exact_replay_returns_original_lease
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store changed_claims_or_reused_jti_conflict
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store scope_and_live_actor_are_revalidated_inside_write
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store transitions_are_audited_cas_bound_and_survive_reopen
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store exact_expiry_replay_persists_expired_state
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store audit_failure_rolls_back_revocation_transition
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store stale_attempt_after_recovery_is_rejected
        cargo test --manifest-path "$source_root/Cargo.toml" -p botbook-store ledger_entry_debug_omits_attempt_and_capability_identifiers
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
