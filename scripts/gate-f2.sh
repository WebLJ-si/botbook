#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

# These focused checks map to the F2 mock/local acceptance: four isolated vendor
# profiles, durable conversation handoff, and a local OpenAI-compatible fallback.
cargo test -p botbook-store codex_and_claude_profiles_have_isolated_paths_and_owner_scope
cargo test -p botbook-store session_history_is_atomic_idempotent_ordered_and_frozen
cargo test -p botbook-store per_task_deferrable_uses_least_busy_selection_even_on_fixed_agent_route
cargo test -p botbook-store configured_route_wake_replays_one_opened_event_after_restart_without_attempt
cargo test -p botbook-store generic_route_retry_does_not_emit_window_opened_event
cargo test -p botbook-daemon routing::tests
cargo test -p botbook-api usage_routes_require_admin_and_expose_observations_without_conversation_content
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
cargo test -p botbook-core runner_lease::tests

# Run every mandatory format, lint, workspace test, dependency and process check.
sh scripts/check-core.sh
python3 scripts/smoke-quota-fallback.py

printf '%s\n' 'COULD NOT TEST: live Claude/Codex subscription quota signals and real account responses (no authorized model requests or provider expiry metadata).'
printf '%s\n' 'COULD NOT TEST: local inference on destination hardware/GPU and physical TrueNAS resource limits.'
printf '%s\n' 'PARTIAL: configured UTC route windows persist and emit a replayable task-event wake; there is no out-of-band OS push. New agents default to estimated cost-aware selection, but this cannot guarantee provider billing cost.'
printf '%s\n' 'PARTIAL: admin-supplied per-profile EUR/token rates produce immutable per-attempt cost estimates; opt-in cost-aware route ranking uses only explicit rates and the target agent measured mix. Live provider billing truth and remaining subscription percentages are unknown.'
printf '%s\n' 'COULD NOT TEST: verified provider subscription expiry metadata/alerts, local model installation and GPU caps on destination hardware, and physical TrueNAS resource limits.'
printf '%s\n' 'NOT DONE: no safe narrow optional bot-container runner was selected; the server must not gain Docker socket/privileged host access.'
printf '%s\n' 'NOT DONE: runner coverage includes a pure lease reducer and Ed25519 capability verification contract only; no independent tenant authorization, durable idempotency/revocation ledger, broker, workload runtime or enforcement exists.'
printf '%s\n' 'PARTIAL: the pure runner lease reducer validates transitions and same-key claim-fingerprint replay in memory; it has no durable ledger, authorization boundary, broker or runtime.'
printf '%s\n' 'NOT DONE: internal F2 requirements remain; this gate intentionally exits nonzero until they are implemented and verified.'
exit 1
