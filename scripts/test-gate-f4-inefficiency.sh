#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
gate="$repo_root/scripts/gate-f4-inefficiency.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/gate-f4-inefficiency.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

mkdir -p "$tmp/bin" "$tmp/repo/crates/store/src" "$tmp/repo/crates/api/src"
cat >"$tmp/bin/cargo" <<'EOF'
#!/bin/sh
printf 'cargo invoked\n' >>"$CARGO_MARKER"
exit 91
EOF
chmod +x "$tmp/bin/cargo"
export PATH="$tmp/bin:$PATH"
export CARGO_MARKER="$tmp/cargo-called"
export INEFFICIENCY_GATE_REPO_ROOT="$tmp/repo"

"$gate" --help >/dev/null
cat >"$tmp/repo/crates/store/src/inefficiency.rs" <<'EOF'
fn synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action() {}
fn synthetic_alternating_agent_calls_report_ping_pong_without_mutation_or_content() {}
fn a_single_reciprocal_pair_does_not_meet_ping_pong_threshold() {}
fn repeated_runs_without_structured_outcomes_are_observed_without_action() {}
fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {}
fn inefficiency_sample_is_capped_and_marks_truncation() {}
fn usage_outcome_report_is_bounded_content_free_and_observe_only() {}
fn migration_22_to_49_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills() {}
EOF
cat >"$tmp/repo/crates/store/src/budgets.rs" <<'EOF'
fn weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom() {}
fn weekly_planner_ignores_prior_weeks_with_unmeasured_attempts() {}
EOF
cat >"$tmp/repo/crates/api/src/usage.rs" <<'EOF'
fn inefficiency_report_is_admin_only_and_never_exposes_task_content() {}
fn weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown() {}
EOF
mkdir -p "$tmp/repo/crates/store/src"
cat >"$tmp/repo/crates/store/src/routes.rs" <<'EOF'
fn migration_22_to_49_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills() {}
EOF
"$gate" --check-only >/dev/null
[ ! -e "$CARGO_MARKER" ] || { printf '%s\n' 'FAIL: check-only invoked Cargo.' >&2; exit 1; }

sed -i.bak '/fn synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action()/d' "$tmp/repo/crates/store/src/inefficiency.rs"
if "$gate" --check-only >"$tmp/missing-selector-output" 2>&1; then
    printf '%s\n' 'FAIL: missing selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action' "$tmp/missing-selector-output"
[ ! -e "$CARGO_MARKER" ] || { printf '%s\n' 'FAIL: selector failure invoked Cargo.' >&2; exit 1; }
printf '%s\n' 'fn synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action() {}' >>"$tmp/repo/crates/store/src/inefficiency.rs"

sed -i.bak '/fn weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom()/d' "$tmp/repo/crates/store/src/budgets.rs"
if "$gate" --check-only >"$tmp/missing-planner-output" 2>&1; then
    printf '%s\n' 'FAIL: missing weekly planner selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom' "$tmp/missing-planner-output"
[ ! -e "$CARGO_MARKER" ] || { printf '%s\n' 'FAIL: planner selector failure invoked Cargo.' >&2; exit 1; }
printf '%s\n' 'PASS: usage-planner/inefficiency gate help/check-only/fail-closed selector fixture.'
