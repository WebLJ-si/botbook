#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: sh scripts/gate-f4-webhook.sh [--help | --check-selectors]

Run focused signed-webhook-to-durable-result store, API and daemon tests.

--check-selectors  Verify exact webhook test selectors without invoking Cargo.
--help             Show this help without invoking Cargo.
EOF
}

if [ -n "${BOTBOOK_ROOT-}" ]; then
    botbook_repo_root=$BOTBOOK_ROOT
else
    botbook_repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
fi
botbook_repo_root=$(CDPATH= cd -- "$botbook_repo_root" && pwd)
cd "$botbook_repo_root"

require_test() {
    botbook_test_file=$1
    botbook_test_name=$2
    if [ ! -f "$botbook_test_file" ]; then
        printf 'COULD NOT TEST: selector source %s is missing.\n' "$botbook_test_file" >&2
        return 1
    fi
    if ! rg -F -q "fn $botbook_test_name(" "$botbook_test_file"; then
        printf 'COULD NOT TEST: expected selector %s in %s is missing.\n' \
            "$botbook_test_name" "$botbook_test_file" >&2
        return 1
    fi
}

check_selectors() {
    if ! command -v rg >/dev/null 2>&1; then
        printf '%s\n' 'COULD NOT TEST: ripgrep (rg) is required for selector checks.' >&2
        return 1
    fi
    require_test crates/store/src/webhooks.rs \
        signed_webhook_is_disabled_by_default_and_replay_is_idempotent
    require_test crates/store/src/webhooks.rs \
        webhook_checks_signature_before_parsing_and_rejects_stale_timestamps
    require_test crates/store/src/webhooks.rs \
        webhook_dispatch_failure_rolls_back_message_task_owner_event_and_audit
    require_test crates/store/src/webhooks.rs \
        webhook_hmac_binds_exact_raw_bytes_and_timestamp
    require_test crates/store/src/webhooks.rs \
        webhook_rate_limit_bounds_new_events_but_keeps_replay_idempotent
    require_test crates/store/src/webhooks.rs \
        webhook_dispatch_rechecks_current_room_membership
    require_test crates/api/src/webhooks.rs \
        public_webhook_route_rejects_bad_signature_before_json_parse
    require_test crates/api/src/webhooks.rs \
        public_webhook_route_accepts_signed_event_and_returns_fixed_durable_task
    require_test crates/api/src/webhooks.rs \
        public_webhook_route_caps_oversized_raw_body_before_handler
    require_test crates/daemon/src/lib.rs \
        signed_webhook_task_persists_result_in_bound_room_after_restart
}

case "${1-}" in
    --help)
        [ "$#" -eq 1 ] || { usage >&2; exit 2; }
        usage
        exit 0
        ;;
    --check-selectors)
        [ "$#" -eq 1 ] || { usage >&2; exit 2; }
        check_selectors
        printf '%s\n' 'PASS: all signed-webhook test selectors are present.'
        exit 0
        ;;
    "")
        [ "$#" -eq 0 ] || { usage >&2; exit 2; }
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac

check_selectors

cargo test -p botbook-store signed_webhook_is_disabled_by_default_and_replay_is_idempotent
cargo test -p botbook-store webhook_checks_signature_before_parsing_and_rejects_stale_timestamps
cargo test -p botbook-store webhook_dispatch_failure_rolls_back_message_task_owner_event_and_audit
cargo test -p botbook-store webhook_hmac_binds_exact_raw_bytes_and_timestamp
cargo test -p botbook-store webhook_rate_limit_bounds_new_events_but_keeps_replay_idempotent
cargo test -p botbook-store webhook_dispatch_rechecks_current_room_membership
cargo test -p botbook-api public_webhook_route_rejects_bad_signature_before_json_parse
cargo test -p botbook-api public_webhook_route_accepts_signed_event_and_returns_fixed_durable_task
cargo test -p botbook-api public_webhook_route_caps_oversized_raw_body_before_handler
cargo test -p botbook-daemon signed_webhook_task_persists_result_in_bound_room_after_restart

printf '%s\n' 'PASS: focused F4 webhook store/API/daemon result-flow tests completed.'
