#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)}
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4.sh [--help|--check-selectors]

The default runs available focused F4 acceptance tests, then reports remaining
phase gaps and exits nonzero until the complete F4 acceptance in
docs/implementation-guide.md is implemented. --check-selectors is a no-Cargo
preflight; it validates present selectors and reports absent acceptance selectors.
EOF
}

require_selector() {
    file=$1
    selector=$2
    if ! grep -Fq "$selector" "$file"; then
        printf 'FAIL: required available-acceptance selector missing: %s :: %s\n' \
            "$file" "$selector" >&2
        return 1
    fi
}

has_selector() {
    file=$1
    selector=$2
    [ -f "$file" ] && grep -Fq "$selector" "$file"
}

check_selectors() {
    require_selector crates/store/migrations/040-scheduled-agent-tasks.sql 'PRAGMA user_version=40;'
    require_selector crates/store/migrations/040-scheduled-agent-tasks.sql \
        'CREATE INDEX collaboration_messages_task_created'
    require_selector crates/store/migrations/040-scheduled-agent-tasks.sql \
        'CREATE INDEX execution_attempt_task_state'
    require_selector crates/store/src/lib.rs 'const SCHEMA_VERSION: i64 = 40;'
    require_selector crates/store/src/schedules.rs \
        schedule_is_default_off_durable_idempotent_and_posts_completion_to_room
    require_selector crates/store/src/schedules.rs \
        scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked
    require_selector crates/store/src/schedules.rs \
        schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap
    require_selector crates/store/src/schedules.rs \
        agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent
    require_selector crates/store/src/schedules.rs \
        unknown_budget_consent_can_only_be_set_with_an_admin_enable
    require_selector crates/store/src/schedules.rs \
        agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable
    require_selector crates/store/src/schedules.rs \
        agent_trigger_limits_are_rechecked_by_the_store
    require_selector crates/store/src/routes.rs \
        migration_22_to_40_restores_route_indexes_and_f3_f4_tables
    require_selector crates/api/src/collaboration.rs \
        scheduled_agent_tasks_are_admin_managed_and_default_off
    require_selector crates/daemon/src/collaboration_worker.rs \
        scheduled_task_worker_dispatches_due_schedules
    require_selector crates/drivers/src/openai_endpoint.rs \
        scheduled_trigger_tool_is_fixed_bounded_and_owner_only
    require_selector crates/daemon/src/lib.rs \
        scheduled_trigger_tool_replays_after_restart_and_runs_only_after_admin_enable
    require_selector crates/store/src/budgets.rs \
        weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom
    require_selector crates/api/src/usage.rs \
        weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown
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

    printf '%s\n' 'PASS: F4 preflight found selectors for schedule delivery, approval-gated agent triggers, stored-usage suggestion, and bounded observe-only report.'
    report_missing_acceptance
}

report_missing_acceptance() {
    if ! has_selector crates/store/src/webhooks.rs webhook_dispatch_task_result_lands_in_authorized_room \
        && ! has_selector crates/api/src/webhooks.rs webhook_dispatch_task_result_lands_in_authorized_room; then
        printf '%s\n' 'NOT DONE: signed webhook intake (HMAC, TTL, rate limits), webhook-to-room task/result delivery, and acceptance selector webhook_dispatch_task_result_lands_in_authorized_room are absent from this worktree; the sibling webhook feature has not been integrated here.'
    fi
    if ! has_selector crates/channels/src/imap.rs imap_test_server_fires_mechanical_rule \
        && ! has_selector crates/store/src/mail_rules.rs imap_test_server_fires_mechanical_rule; then
        printf '%s\n' 'NOT DONE: IMAP mail application, mechanical rule, test-server fixture, and selector imap_test_server_fires_mechanical_rule are absent.'
        printf '%s\n' 'COULD NOT TEST: live IMAP/SMTP service behavior and credentials were not supplied or exercised.'
    fi
    printf '%s\n' 'NOT DONE: full inefficiency protection remains incomplete. This branch reports only repeated failed attempts with identical provider-reported token metadata and no output; it cannot establish semantic progress. Graded warn/correct/pause/stop actions and broader no-progress detection remain absent. Other reports are bounded heuristics and take no action.'
    printf '%s\n' 'PARTIAL: an agent may request a bounded same-room scheduled trigger, but every request is disabled until an administrator enables it; arbitrary agent-created webhooks or mechanical triggers are not supported.'
    printf '%s\n' 'NOT DONE: remaining F4 guide scope is not complete: MCP tool server, script CLI, context compaction, skills, triggered mechanical-operation library, bounded agent loops, full-server backup/retention/deletion, complete observability, and dashboard/widget SSE refresh.'
    printf '%s\n' 'COULD NOT TEST: provider-reported remaining subscription quota is unavailable; weekly planner acceptance is limited to suggestions derived from persisted measurements and configured budget headroom.'
}

run_available_tests() {
    cargo test -p botbook-store schedule_is_default_off_durable_idempotent_and_posts_completion_to_room
    cargo test -p botbook-store scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked
    cargo test -p botbook-store schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap
    cargo test -p botbook-store agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent
    cargo test -p botbook-store unknown_budget_consent_can_only_be_set_with_an_admin_enable
    cargo test -p botbook-store agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable
    cargo test -p botbook-store agent_trigger_limits_are_rechecked_by_the_store
    cargo test -p botbook-store migration_22_to_40_restores_route_indexes_and_f3_f4_tables
    cargo test -p botbook-api scheduled_agent_tasks_are_admin_managed_and_default_off
    cargo test -p botbook-daemon scheduled_task_worker_dispatches_due_schedules
    cargo test -p botbook-drivers scheduled_trigger_tool_is_fixed_bounded_and_owner_only
    cargo test -p botbook-daemon scheduled_trigger_tool_replays_after_restart_and_runs_only_after_admin_enable
    cargo test -p botbook-store weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom
    cargo test -p botbook-api weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown
    cargo test -p botbook-store repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only
    cargo test -p botbook-store inefficiency_flags_synthetic_repeating_agent_without_stopping
    cargo test -p botbook-store near_identical_agent_messages_are_reported_without_content
    cargo test -p botbook-store ping_pong_thread_is_reported_without_changing_task_state
    cargo test -p botbook-store poor_usage_to_progress_flags_only_relative_provider_reported_outliers
    cargo test -p botbook-api inefficiency_report_is_admin_only_and_never_exposes_task_content
}

case "${1:-}" in
    --help|-h)
        usage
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
run_available_tests
sh scripts/check-core.sh
printf '%s\n' 'F4 phase gate result: NOT DONE (see the explicit guide-scope gaps above).' >&2
exit 1
