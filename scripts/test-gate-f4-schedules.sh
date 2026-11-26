#!/bin/sh
set -eu
repo=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT HUP INT TERM
mkdir -p "$temporary/scripts" "$temporary/crates/store/migrations" "$temporary/crates/store/src" "$temporary/crates/api/src" "$temporary/crates/daemon/src"
cp "$repo/scripts/gate-f4-schedules.sh" "$temporary/scripts/"
cat >"$temporary/crates/store/migrations/040-scheduled-agent-tasks.sql" <<'EOF'
CREATE INDEX collaboration_messages_task_created ON collaboration_messages(task_id,created_at DESC,sequence DESC);
PRAGMA user_version=40;
EOF
cat >"$temporary/crates/store/src/routes.rs" <<'EOF'
fn migration_22_to_40_restores_route_indexes_and_f3_f4_tables() {}
EOF
cat >"$temporary/crates/store/src/schedules.rs" <<'EOF'
fn schedule_is_default_off_durable_idempotent_and_posts_completion_to_room() {}
fn scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked() {}
fn schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap() {}
EOF
cat >"$temporary/crates/api/src/collaboration.rs" <<'EOF'
fn scheduled_agent_tasks_are_admin_managed_and_default_off() {}
EOF
cat >"$temporary/crates/daemon/src/collaboration_worker.rs" <<'EOF'
fn scheduled_task_worker_dispatches_due_schedules() {}
EOF
BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --check-selectors
if BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --unknown >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: unknown gate option was accepted.' >&2
    exit 1
fi
rm "$temporary/crates/daemon/src/collaboration_worker.rs"
if BOTBOOK_ROOT="$temporary" sh "$temporary/scripts/gate-f4-schedules.sh" --check-selectors >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing daemon selector was accepted.' >&2
    exit 1
fi
printf '%s\n' 'PASS: F4 schedule selector fixture fails closed without invoking Cargo.'
