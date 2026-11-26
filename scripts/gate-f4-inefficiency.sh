#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)}
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4-inefficiency.sh [--help|--check-selectors]

Runs focused, deterministic observe-only inefficiency detector tests.
--check-selectors validates the bounded test set without invoking Cargo.
This is a detector sub-gate, not the full F4 phase gate.
EOF
}

require_selector() {
    file=$1
    selector=$2
    if ! grep -Fq "$selector" "$file"; then
        printf 'FAIL: required selector missing: %s :: %s\n' "$file" "$selector" >&2
        return 1
    fi
}

check_selectors() {
    require_selector crates/store/src/inefficiency.rs \
        repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only
    require_selector crates/store/src/inefficiency.rs \
        inefficiency_flags_synthetic_repeating_agent_without_stopping
    require_selector crates/store/src/inefficiency.rs \
        near_identical_agent_messages_are_reported_without_content
    require_selector crates/store/src/inefficiency.rs \
        ping_pong_thread_is_reported_without_changing_task_state
    require_selector crates/store/src/inefficiency.rs \
        poor_usage_to_progress_flags_only_relative_provider_reported_outliers
    require_selector crates/store/src/inefficiency.rs \
        no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions
    require_selector crates/api/src/usage.rs \
        inefficiency_report_is_admin_only_and_never_exposes_task_content
    printf '%s\n' 'PASS: bounded observe-only detector and API selectors are present.'
}

case "${1:-}" in
    --help|-h) usage; exit 0 ;;
    --check-selectors) check_selectors; exit 0 ;;
    '') ;;
    *) printf '%s\n' 'Unknown option; use --help.' >&2; exit 2 ;;
esac

check_selectors
cargo test -p botbook-store repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only
cargo test -p botbook-store inefficiency_flags_synthetic_repeating_agent_without_stopping
cargo test -p botbook-store near_identical_agent_messages_are_reported_without_content
cargo test -p botbook-store ping_pong_thread_is_reported_without_changing_task_state
cargo test -p botbook-store poor_usage_to_progress_flags_only_relative_provider_reported_outliers
cargo test -p botbook-store no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions
cargo test -p botbook-api inefficiency_report_is_admin_only_and_never_exposes_task_content
