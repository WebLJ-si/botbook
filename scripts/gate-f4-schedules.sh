#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)}
cd "$ROOT"

check_selectors() {
    grep -Fq 'PRAGMA user_version=48;' crates/store/migrations/048-scheduled-agent-tasks.sql
    grep -Fq 'CREATE INDEX collaboration_messages_task_created' crates/store/migrations/048-scheduled-agent-tasks.sql
    grep -Fq 'const SCHEMA_VERSION: i64 = 49;' crates/store/src/lib.rs
    grep -Fq '048-scheduled-agent-tasks.sql' crates/store/src/lib.rs
    grep -Fq 'migration_22_to_49_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills' crates/store/src/routes.rs
    grep -Fq "pragma_table_info('scheduled_agent_occurrences') WHERE name='schedule_revision'" crates/store/src/routes.rs
    grep -Fq 'opening_incomplete_schema_48_fails_closed_without_ddl' crates/store/src/lib.rs
    grep -Fq 'opening_incomplete_schema_47_fails_closed_without_ddl' crates/store/src/lib.rs
    grep -Fq 'opening_schema_47_with_schedule_migration_markers_fails_before_ddl' crates/store/src/lib.rs
    grep -Fq 'snapshot_for_task(&tx, task_id, value.agent_id, clock)' crates/store/src/schedules.rs
    grep -Fq 'schedule_is_default_off_durable_idempotent_and_posts_completion_to_room' crates/store/src/schedules.rs
    grep -Fq 'scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked' crates/store/src/schedules.rs
    grep -Fq 'disable_then_reenable_does_not_restore_running_occurrence_authority' crates/store/src/schedules.rs
    grep -Fq 'schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap' crates/store/src/schedules.rs
    grep -Fq 'agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent' crates/store/src/schedules.rs
    grep -Fq 'unknown_budget_consent_can_only_be_set_with_an_admin_enable' crates/store/src/schedules.rs
    grep -Fq 'agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable' crates/store/src/schedules.rs
    grep -Fq 'agent_trigger_limits_are_rechecked_by_the_store' crates/store/src/schedules.rs
    grep -Fq 'scheduled_trigger_tool_replays_after_restart_and_runs_only_after_admin_enable' crates/daemon/src/lib.rs
    grep -Fq 'scheduled_trigger_tool_is_fixed_bounded_and_owner_only' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'scheduled_agent_tasks_are_admin_managed_and_default_off' crates/api/src/collaboration.rs
    grep -Fq 'scheduled_task_worker_dispatches_due_schedules' crates/daemon/src/collaboration_worker.rs
    printf '%s\n' 'PASS: F4 schedule and approval-gated agent-trigger selectors are present.'
}

case "${1:-}" in
    --help|-h)
        printf '%s\n' 'Usage: scripts/gate-f4-schedules.sh [--help|--check-selectors]' \
            'Runs focused scheduled-agent-task tests. This is a sub-gate, not the full F4 gate.'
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
cargo test -p botbook-store schedule_is_default_off_durable_idempotent_and_posts_completion_to_room
cargo test -p botbook-store scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked
cargo test -p botbook-store disable_then_reenable_does_not_restore_running_occurrence_authority
cargo test -p botbook-store schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap
cargo test -p botbook-store agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent
cargo test -p botbook-store unknown_budget_consent_can_only_be_set_with_an_admin_enable
cargo test -p botbook-store agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable
cargo test -p botbook-store agent_trigger_limits_are_rechecked_by_the_store
cargo test -p botbook-store migration_22_to_49_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills
cargo test -p botbook-store opening_incomplete_schema_48_fails_closed_without_ddl
cargo test -p botbook-store opening_schema_47_with_schedule_migration_markers_fails_before_ddl
cargo test -p botbook-daemon scheduled_trigger_tool_replays_after_restart_and_runs_only_after_admin_enable
cargo test -p botbook-drivers scheduled_trigger_tool_is_fixed_bounded_and_owner_only
cargo test -p botbook-api scheduled_agent_tasks_are_admin_managed_and_default_off
cargo test -p botbook-daemon scheduled_task_worker_dispatches_due_schedules
