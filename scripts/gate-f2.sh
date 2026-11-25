#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

report_f2_gaps() {
    printf '%s\n' 'NOT DONE: no local-model installation command or managed local inference runtime is implemented.'
    printf '%s\n' 'NOT DONE: GPU/device/power caps for an installed local model are not implemented.'
    printf '%s\n' 'COULD NOT TEST: local-model inference and GPU cap enforcement on destination hardware or physical TrueNAS; no qualified local-model/GPU host is available.'
    printf '%s\n' 'NOT DONE: proactive login-expiry alerts are not implemented; current provider integrations expose no verified expiry timestamp.'
    printf '%s\n' 'COULD NOT TEST: trustworthy provider expiry timestamps/signals and real account-driven expiry alerts; no verified provider metadata or authorized live-account test is available.'
    printf '%s\n' 'NOT DONE: no safe narrow optional bot-container runner or broker is implemented; the server must not gain Docker socket/privileged host access.'
    printf '%s\n' 'COULD NOT TEST: runner revocation, resource limits, profile isolation, and destination Linux/TrueNAS enforcement; no supported broker/host smoke environment is available.'
}

# Print gaps before build/tests so they remain visible if disk or another check fails.
report_f2_gaps

# Focused F2 coverage: isolated profiles, routing/fallback policy, durable handoff,
# preferences, usage/budgets, local endpoint protocol, and configured price estimates.
cargo test -p botbook-store codex_and_claude_profiles_have_isolated_paths_and_owner_scope
cargo test -p botbook-store session_history_is_atomic_idempotent_ordered_and_frozen
cargo test -p botbook-store per_task_deferrable_uses_least_busy_selection_even_on_fixed_agent_route
cargo test -p botbook-store configured_route_wake_replays_one_opened_event_after_restart_without_attempt
cargo test -p botbook-store generic_route_retry_does_not_emit_window_opened_event
cargo test -p botbook-drivers router::tests
cargo test -p botbook-daemon routing::tests
cargo test -p botbook-drivers openai_endpoint::tests
cargo test -p botbook-store preferences::tests
cargo test -p botbook-store budgets::tests
cargo test -p botbook-api usage_routes_require_admin_and_expose_observations_without_conversation_content
cargo test -p botbook-api organization_budget_is_admin_only_revisioned_and_observe_only
cargo test -p botbook-store weekly_planner_reports_rolling_windows_and_only_suggests_measured_headroom
cargo test -p botbook-store weekly_planner_ignores_prior_weeks_with_unmeasured_attempts
cargo test -p botbook-store weekly_planner_no_data_stays_unknown_and_profile_output_is_bounded
cargo test -p botbook-api weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown
cargo test -p botbook-store profile_pricing_
cargo test -p botbook-api profile_pricing_api_is_admin_only_and_uses_revisioned_decimal_rates
cargo test -p botbook-store cost_aware_uses_measured_agent_mix_and_unknowns_keep_manual_order
cargo test -p botbook-store cost_aware_without_measured_mix_keeps_manual_order_and_records_once
cargo test -p botbook-store only_new_agents_default_to_cost_aware_and_frozen_routes_survive_overrides
cargo test -p botbook-api route_settings_require_admin_and_use_optimistic_revision

# Run every mandatory format, lint, workspace test, dependency and process check.
sh scripts/check-core.sh

printf '%s\n' 'COULD NOT TEST: live Claude/Codex subscription quota signals and real account responses (no authorized model requests or provider expiry metadata).'
printf '%s\n' 'PARTIAL: configured UTC route windows persist and emit a replayable task-event wake; there is no out-of-band OS push. New agents default to estimated cost-aware selection, but this cannot guarantee provider billing cost.'
printf '%s\n' 'PARTIAL: admin-supplied per-profile EUR/token rates produce immutable per-attempt cost estimates; opt-in cost-aware route ranking uses only explicit rates and the target agent measured mix. Live provider billing truth and remaining subscription percentages are unknown.'
printf '%s\n' 'NOT DONE: internal F2 requirements remain; this gate intentionally exits nonzero until they are implemented and verified.'
exit 1
