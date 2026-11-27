#!/bin/sh
set -eu
repo=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT HUP INT TERM
mkdir -p "$temporary/scripts" "$temporary/bin" "$temporary/crates/store/src" \
    "$temporary/crates/store/migrations" \
    "$temporary/crates/api/src" "$temporary/crates/daemon/src" \
    "$temporary/crates/drivers/src"
cp "$repo/scripts/gate-f4.sh" "$temporary/scripts/"
cat >"$temporary/bin/cargo" <<'EOF'
#!/bin/sh
touch "${CARGO_CALLED_MARKER:?}"
exit 0
EOF
chmod +x "$temporary/bin/cargo"
cat >"$temporary/scripts/check-core.sh" <<'EOF'
#!/bin/sh
touch "${CORE_CALLED_MARKER:?}"
EOF
cat >"$temporary/crates/store/migrations/040-scheduled-agent-tasks.sql" <<'EOF'
CREATE INDEX collaboration_messages_task_created ON collaboration_messages(task_id,created_at DESC,sequence DESC);
CREATE INDEX execution_attempt_task_state ON execution_attempts(task_id,state);
PRAGMA user_version=40;
EOF
cat >"$temporary/crates/store/src/lib.rs" <<'EOF'
const SCHEMA_VERSION: i64 = 40;
EOF
cat >"$temporary/crates/store/src/schedules.rs" <<'EOF'
fn schedule_is_default_off_durable_idempotent_and_posts_completion_to_room() {}
fn scheduled_dispatch_stops_when_creator_token_or_schedule_is_revoked() {}
fn schedule_creation_is_admin_only_and_bounds_interval_and_hourly_cap() {}
fn agent_schedule_trigger_request_is_disabled_fixed_scope_and_idempotent() {}
fn unknown_budget_consent_can_only_be_set_with_an_admin_enable() {}
fn agent_trigger_audit_failure_rolls_back_request_and_keeps_intent_retryable() {}
fn agent_trigger_limits_are_rechecked_by_the_store() {}
EOF
cat >"$temporary/crates/store/src/routes.rs" <<'EOF'
fn migration_22_to_40_restores_route_indexes_and_f3_f4_tables() {}
EOF
cat >"$temporary/crates/api/src/collaboration.rs" <<'EOF'
fn scheduled_agent_tasks_are_admin_managed_and_default_off() {}
EOF
cat >"$temporary/crates/daemon/src/collaboration_worker.rs" <<'EOF'
fn scheduled_task_worker_dispatches_due_schedules() {}
EOF
cat >"$temporary/crates/drivers/src/openai_endpoint.rs" <<'EOF'
fn scheduled_trigger_tool_is_fixed_bounded_and_owner_only() {}
EOF
cat >"$temporary/crates/daemon/src/lib.rs" <<'EOF'
fn scheduled_trigger_tool_replays_after_restart_and_runs_only_after_admin_enable() {}
EOF
cat >"$temporary/crates/store/src/budgets.rs" <<'EOF'
fn weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom() {}
EOF
cat >"$temporary/crates/api/src/usage.rs" <<'EOF'
fn weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown() {}
fn inefficiency_report_is_admin_only_and_never_exposes_task_content() {}
EOF
cat >"$temporary/crates/store/src/inefficiency.rs" <<'EOF'
fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {}
fn inefficiency_flags_synthetic_repeating_agent_without_stopping() {}
fn near_identical_agent_messages_are_reported_without_content() {}
fn ping_pong_thread_is_reported_without_changing_task_state() {}
fn poor_usage_to_progress_flags_only_relative_provider_reported_outliers() {}
fn no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions() {}
EOF

marker="$temporary/cargo-called"
if ! BOTBOOK_ROOT="$temporary" CARGO_CALLED_MARKER="$marker" PATH="$temporary/bin:$PATH" \
    sh "$temporary/scripts/gate-f4.sh" --check-selectors >"$temporary/preflight.out"; then
    printf '%s\n' 'FAIL: no-Cargo preflight rejected the present acceptance selectors.' >&2
    exit 1
fi
if [ -e "$marker" ]; then
    printf '%s\n' 'FAIL: --check-selectors invoked Cargo.' >&2
    exit 1
fi
for expected in \
    'NOT DONE: signed webhook intake (HMAC, TTL, rate limits), webhook-to-room task/result delivery' \
    'NOT DONE: IMAP mail application, mechanical rule, test-server fixture' \
    'PARTIAL: an agent may request a bounded same-room scheduled trigger' \
    'NOT DONE: full inefficiency protection remains incomplete. This branch reports only repeated failed attempts' \
    'COULD NOT TEST: provider-reported remaining subscription quota is unavailable'; do
    if ! grep -Fq "$expected" "$temporary/preflight.out"; then
        printf 'FAIL: preflight omitted expected gap: %s\n' "$expected" >&2
        exit 1
    fi
done
rm "$temporary/crates/daemon/src/collaboration_worker.rs"
if BOTBOOK_ROOT="$temporary" CARGO_CALLED_MARKER="$marker" PATH="$temporary/bin:$PATH" \
    sh "$temporary/scripts/gate-f4.sh" --check-selectors >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing acceptance selector was accepted.' >&2
    exit 1
fi
if [ -e "$marker" ]; then
    printf '%s\n' 'FAIL: failed preflight invoked Cargo.' >&2
    exit 1
fi
cat >"$temporary/crates/daemon/src/collaboration_worker.rs" <<'EOF'
fn scheduled_task_worker_dispatches_due_schedules() {}
EOF
cat >"$temporary/crates/store/src/inefficiency.rs" <<'EOF'
fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {}
fn near_identical_agent_messages_are_reported_without_content() {}
fn ping_pong_thread_is_reported_without_changing_task_state() {}
fn poor_usage_to_progress_flags_only_relative_provider_reported_outliers() {}
fn no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions() {}
EOF
if BOTBOOK_ROOT="$temporary" CARGO_CALLED_MARKER="$marker" PATH="$temporary/bin:$PATH" \
    sh "$temporary/scripts/gate-f4.sh" --check-selectors >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing repeating-agent selector was accepted.' >&2
    exit 1
fi
if [ -e "$marker" ]; then
    printf '%s\n' 'FAIL: missing repeating-agent selector invoked Cargo.' >&2
    exit 1
fi
cat >"$temporary/crates/store/src/inefficiency.rs" <<'EOF'
fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {}
fn inefficiency_flags_synthetic_repeating_agent_without_stopping() {}
fn near_identical_agent_messages_are_reported_without_content() {}
fn ping_pong_thread_is_reported_without_changing_task_state() {}
fn poor_usage_to_progress_flags_only_relative_provider_reported_outliers() {}
fn no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions() {}
EOF
core_marker="$temporary/core-called"
if BOTBOOK_ROOT="$temporary" CARGO_CALLED_MARKER="$marker" \
    CORE_CALLED_MARKER="$core_marker" PATH="$temporary/bin:$PATH" \
    sh "$temporary/scripts/gate-f4.sh" >"$temporary/full-gate.out" 2>&1; then
    printf '%s\n' 'FAIL: incomplete F4 gate unexpectedly passed.' >&2
    exit 1
fi
if [ ! -e "$marker" ] || [ ! -e "$core_marker" ] || \
    ! grep -Fq 'F4 phase gate result: NOT DONE' "$temporary/full-gate.out"; then
    printf '%s\n' 'FAIL: default gate did not run mocked checks and report its incomplete status.' >&2
    exit 1
fi
printf '%s\n' 'PASS: F4 preflight validates selectors without Cargo; mocked full gate reports gaps and exits nonzero.'
