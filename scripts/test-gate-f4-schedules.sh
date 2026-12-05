#!/bin/sh
set -eu
repo=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT HUP INT TERM
mkdir -p "$temporary/scripts" "$temporary/crates/store/migrations" "$temporary/crates/store/src" "$temporary/crates/api/src" "$temporary/crates/daemon/src" "$temporary/crates/drivers/src"
cp "$repo/scripts/gate-f4-schedules.sh" "$temporary/scripts/"
cat >"$temporary/crates/store/migrations/048-scheduled-agent-tasks.sql" <<'EOF'
CREATE INDEX collaboration_messages_task_created ON collaboration_messages(task_id,created_at DESC,sequence DESC);
PRAGMA user_version=48;
EOF
cat >"$temporary/crates/store/src/routes.rs" <<'EOF'
fn migration_22_to_54_restores_route_indexes_and_all_f3_f4_f5_tables() {}
pragma_table_info('scheduled_agent_occurrences') WHERE name='schedule_revision'
EOF
cat >"$temporary/crates/store/src/lib.rs" <<'EOF'
const SCHEMA_VERSION: i64 = 57;
"../migrations/048-scheduled-agent-tasks.sql";
fn opening_incomplete_schema_47_fails_closed_without_ddl() {}
fn opening_incomplete_schema_48_fails_closed_without_ddl() {}
fn opening_schema_47_with_schedule_migration_markers_fails_before_ddl() {}
EOF
cat >"$temporary/crates/store/src/schedules.rs" <<'EOF'
fn schedule_is_default_off_durable_idempotent_and_posts_completion_to_room() {}
fn scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked() {}
fn disable_then_reenable_does_not_restore_running_occurrence_authority() {}
fn schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap() {}
fn agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent() {}
fn unknown_budget_consent_can_only_be_set_with_an_admin_enable() {}
fn agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable() {}
fn agent_trigger_limits_are_rechecked_by_the_store() {}
fn snapshot_for_task(&tx, task_id, value.agent_id, clock) {}
EOF
cat >"$temporary/crates/api/src/collaboration.rs" <<'EOF'
fn scheduled_agent_tasks_are_admin_managed_and_default_off() {}
EOF
cat >"$temporary/crates/daemon/src/collaboration_worker.rs" <<'EOF'
fn scheduled_task_worker_dispatches_due_schedules() {}
EOF
cat >"$temporary/crates/daemon/src/lib.rs" <<'EOF'
fn scheduled_trigger_tool_replays_after_restart_and_runs_only_after_admin_enable() {}
EOF
cat >"$temporary/crates/drivers/src/openai_endpoint.rs" <<'EOF'
fn scheduled_trigger_tool_is_fixed_bounded_and_owner_only() {}
EOF
if ! BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --check-selectors; then
    BOTBOOK_ROOT="$temporary" sh -x "$temporary/scripts/gate-f4-schedules.sh" --check-selectors >&2 || true
    printf '%s\n' 'FAIL: complete schedule selector fixture unexpectedly failed.' >&2
    exit 1
fi
if BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --unknown >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: unknown gate option was accepted.' >&2
    exit 1
fi
# A later schema still includes the schedule migration; an earlier one does not.
for version in 99 47; do
    sed "s/i64 = [0-9]*;/i64 = $version;/" "$temporary/crates/store/src/lib.rs" >"$temporary/lib.rs"
    cp "$temporary/lib.rs" "$temporary/crates/store/src/lib.rs"
    result=pass
    BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --check-selectors >/dev/null 2>&1 || result=fail
    case "$version:$result" in
        99:pass|47:fail) ;;
        *) printf 'FAIL: schema %s gave %s.\n' "$version" "$result" >&2; exit 1 ;;
    esac
done
sed "s/i64 = [0-9]*;/i64 = 57;/" "$temporary/lib.rs" >"$temporary/crates/store/src/lib.rs"
rm "$temporary/crates/daemon/src/collaboration_worker.rs"
if BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --check-selectors >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing daemon selector was accepted.' >&2
    exit 1
fi
printf '%s\n' 'PASS: F4 schedule selector fixture fails closed without invoking Cargo.'
