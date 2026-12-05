#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)}
cd "$ROOT"

check_selectors() {
    check_contains crates/store/migrations/049-inbound-webhooks.sql 'PRAGMA user_version=49;' || return 1
    [ "$(sed -n 's/^const SCHEMA_VERSION: i64 = \([0-9]*\);.*/\1/p' crates/store/src/lib.rs)" -ge 49 ] || {
        printf '%s\n' 'MISSING: SCHEMA_VERSION of at least 49 (crates/store/src/lib.rs)' >&2
        return 1
    }
    check_contains crates/store/src/lib.rs '049-inbound-webhooks.sql' || return 1
    check_contains crates/store/migrations/049-inbound-webhooks.sql 'webhook_revision INTEGER NOT NULL' || return 1
    check_contains crates/store/src/routes.rs 'migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables' || return 1
    check_contains crates/store/src/lib.rs 'opening_incomplete_schema_49_fails_closed_without_ddl' || return 1
    check_contains crates/store/src/lib.rs 'opening_schema_48_with_webhook_markers_fails_before_ddl' || return 1
    check_contains crates/store/src/webhooks.rs 'signed_webhook_is_disabled_by_default_and_replay_is_idempotent' || return 1
    check_contains crates/store/src/webhooks.rs 'webhook_checks_signature_before_parsing_and_rejects_stale_timestamps' || return 1
    check_contains crates/store/src/webhooks.rs 'webhook_dispatch_failure_rolls_back_message_task_owner_event_and_audit' || return 1
    check_contains crates/store/src/webhooks.rs 'webhook_dispatch_rechecks_current_room_membership' || return 1
    check_contains crates/store/src/webhooks.rs 'webhook_rate_limit_bounds_new_events_but_keeps_replay_idempotent' || return 1
    check_contains crates/store/src/webhooks.rs 'webhook_hmac_binds_exact_raw_body_and_timestamp' || return 1
    check_contains crates/api/src/webhooks.rs 'webhook_ingress_limit_fails_fast_before_blocking_work' || return 1
    check_contains crates/api/src/webhooks.rs 'public_webhook_route_rejects_bad_signature_before_json_parse' || return 1
    check_contains crates/api/src/webhooks.rs 'public_webhook_route_replays_the_same_fixed_destination_task' || return 1
    check_contains crates/daemon/src/lib.rs 'signed_webhook_task_persists_result_in_bound_room_after_restart' || return 1
    printf '%s\n' 'PASS: F4 signed-webhook selectors and schema49 lineage are present.'
}

check_contains() {
    file=$1
    selector=$2
    if [ ! -f "$file" ] || ! grep -Fq "$selector" "$file"; then
        printf 'MISSING SELECTOR: %s (%s)\n' "$selector" "$file" >&2
        return 1
    fi
}

case "${1:-}" in
    --help|-h)
        printf '%s\n' 'Usage: scripts/gate-f4-webhook.sh [--help|--check-selectors]' \
            'Verify exact webhook test selectors without invoking Cargo.' \
            'Runs focused signed-webhook store/API/daemon tests; this is not the full F4 gate.'
        exit 0
        ;;
    --check-selectors)
        check_selectors
        exit 0
        ;;
    '') ;;
    *) printf '%s\n' 'Unknown option; use --help.' >&2; exit 2 ;;
esac

check_selectors
cargo test -p botbook-store signed_webhook_is_disabled_by_default_and_replay_is_idempotent
cargo test -p botbook-store webhook_checks_signature_before_parsing_and_rejects_stale_timestamps
cargo test -p botbook-store webhook_dispatch_failure_rolls_back_message_task_owner_event_and_audit
cargo test -p botbook-store webhook_dispatch_rechecks_current_room_membership
cargo test -p botbook-store webhook_rate_limit_bounds_new_events_but_keeps_replay_idempotent
cargo test -p botbook-store webhook_hmac_binds_exact_raw_body_and_timestamp
cargo test -p botbook-api webhook_ingress_limit_fails_fast_before_blocking_work
cargo test -p botbook-api public_webhook_route_rejects_bad_signature_before_json_parse
cargo test -p botbook-api public_webhook_route_replays_the_same_fixed_destination_task
cargo test -p botbook-daemon signed_webhook_task_persists_result_in_bound_room_after_restart
cargo test -p botbook-store migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables
cargo test -p botbook-store opening_incomplete_schema_49_fails_closed_without_ddl
cargo test -p botbook-store opening_schema_48_with_webhook_markers_fails_before_ddl
printf '%s\n' 'PASS: focused F4 webhook tests completed.'
