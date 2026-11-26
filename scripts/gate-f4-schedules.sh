#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)}
cd "$ROOT"

check_selectors() {
    grep -Fq 'PRAGMA user_version=40;' crates/store/migrations/040-scheduled-agent-tasks.sql
    grep -Fq 'CREATE INDEX collaboration_messages_task_created' crates/store/migrations/040-scheduled-agent-tasks.sql
    grep -Fq 'migration_22_to_40_restores_route_indexes_and_f3_f4_tables' crates/store/src/routes.rs
    grep -Fq 'schedule_is_default_off_durable_idempotent_and_posts_completion_to_room' crates/store/src/schedules.rs
    grep -Fq 'scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked' crates/store/src/schedules.rs
    grep -Fq 'schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap' crates/store/src/schedules.rs
    grep -Fq 'scheduled_agent_tasks_are_admin_managed_and_default_off' crates/api/src/collaboration.rs
    grep -Fq 'scheduled_task_worker_dispatches_due_schedules' crates/daemon/src/collaboration_worker.rs
    printf '%s\n' 'PASS: F4 schedule migration, store, API and daemon selectors are present.'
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
cargo test -p botbook-store schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap
cargo test -p botbook-store migration_22_to_40_restores_route_indexes_and_f3_f4_tables
cargo test -p botbook-api scheduled_agent_tasks_are_admin_managed_and_default_off
cargo test -p botbook-daemon scheduled_task_worker_dispatches_due_schedules
