#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4-inefficiency.sh [--help | --check-only]

Run focused tests for the bounded, admin-only, observe-only inefficiency signals.
The near-duplicate detector compares ephemeral normalized text from at most 200
tasks. Ping-pong uses only completed, provenance-checked bus metadata: at least
two calls in each direction between the same agents and room across at least four
distinct sender tasks in seven days. This provisional signal never changes tasks.
No-progress is a conservative proxy: at least three `running` events among the last
20 events for each of at least two recently completed tasks by one agent, with no
structured result submission or artifact transfer.
Usage outcomes are descriptive only: at most 200 recent tasks and 20 indexed attempts
per task, complete provider-reported usage only, and structured-result/artifact
presence proxies. No content is read by this section and no efficiency judgment is made.
The weekly planner is separate: it suggests only explicit organization token-budget
headroom and never estimates provider or per-profile subscription quota.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify required test selectors without invoking Cargo.

Run mode requires INEFFICIENCY_GATE_MIN_FREE_KB available disk space (default
5242880 KiB / 5 GiB). Workspace verification and the full F4 gate remain separate.
EOF
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) check_only=1 ;;
    "") check_only=0 ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

repo_root=${INEFFICIENCY_GATE_REPO_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

check_selector() {
    file=$1
    selector=$2
    if [ ! -f "$repo_root/$file" ] || ! grep -Fq "fn $selector" "$repo_root/$file"; then
        printf 'MISSING SELECTOR: %s (%s)\n' "$selector" "$file" >&2
        return 1
    fi
}

if ! check_selector crates/store/src/inefficiency.rs synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action \
    || ! check_selector crates/store/src/inefficiency.rs synthetic_alternating_agent_calls_report_ping_pong_without_mutation_or_content \
    || ! check_selector crates/store/src/inefficiency.rs a_single_reciprocal_pair_does_not_meet_ping_pong_threshold \
    || ! check_selector crates/store/src/inefficiency.rs repeated_runs_without_structured_outcomes_are_observed_without_action \
    || ! check_selector crates/store/src/inefficiency.rs repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only \
    || ! check_selector crates/store/src/inefficiency.rs inefficiency_sample_is_capped_and_marks_truncation \
    || ! check_selector crates/store/src/inefficiency.rs usage_outcome_report_is_bounded_content_free_and_observe_only \
    || ! check_selector crates/store/src/budgets.rs weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom \
    || ! check_selector crates/store/src/budgets.rs weekly_planner_ignores_prior_weeks_with_unmeasured_attempts \
    || ! check_selector crates/api/src/usage.rs weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown \
    || ! check_selector crates/store/src/routes.rs migration_22_to_50_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills \
    || ! check_selector crates/api/src/usage.rs inefficiency_report_is_admin_only_and_never_exposes_task_content; then
    printf '%s\n' 'FAIL: inefficiency selector preflight; Cargo was not invoked.' >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    exit 1
fi

if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: all twelve usage-planner/inefficiency observe-only/auth/bounds/migration selectors are present.'
    printf '%s\n' 'Rust verification: NOT DONE (selector presence only; Cargo was not invoked).'
    exit 0
fi

minimum_kb=${INEFFICIENCY_GATE_MIN_FREE_KB:-5242880}
available_kb=$(df -Pk "$repo_root" | awk 'NR == 2 { print $4 }')
case "$available_kb:$minimum_kb" in
    *[!0-9:]*|:*|*:) printf '%s\n' 'FAIL: unable to read numeric free-space threshold.' >&2; exit 2 ;;
esac
if [ "$available_kb" -lt "$minimum_kb" ]; then
    printf 'COULD NOT TEST: %s KiB free is below the %s KiB inefficiency gate threshold; Cargo was not invoked.\n' "$available_kb" "$minimum_kb" >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    exit 1
fi

cd "$repo_root"
cargo test -p botbook-store synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action
cargo test -p botbook-store synthetic_alternating_agent_calls_report_ping_pong_without_mutation_or_content
cargo test -p botbook-store a_single_reciprocal_pair_does_not_meet_ping_pong_threshold
cargo test -p botbook-store repeated_runs_without_structured_outcomes_are_observed_without_action
cargo test -p botbook-store repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only
cargo test -p botbook-store inefficiency_sample_is_capped_and_marks_truncation
cargo test -p botbook-store usage_outcome_report_is_bounded_content_free_and_observe_only
cargo test -p botbook-store weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom
cargo test -p botbook-store weekly_planner_ignores_prior_weeks_with_unmeasured_attempts
cargo test -p botbook-api weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown
cargo test -p botbook-store migration_22_to_50_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills
cargo test -p botbook-api inefficiency_report_is_admin_only_and_never_exposes_task_content

printf '%s\n' 'PASS: focused inefficiency selectors completed.'
printf '%s\n' 'F4 remains PARTIAL: the weekly suggestion is configured organization token-budget headroom, not provider quota; usage outcomes are descriptive proxies, not semantic progress; threshold calibration and detector actions remain unimplemented.'
