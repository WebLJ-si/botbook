#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

# These focused checks map to the F2 mock/local acceptance: four isolated vendor
# profiles, durable conversation handoff, and a local OpenAI-compatible fallback.
cargo test -p botbook-store codex_and_claude_profiles_have_isolated_paths_and_owner_scope
cargo test -p botbook-store session_history_is_atomic_idempotent_ordered_and_frozen
cargo test -p botbook-store per_task_deferrable_uses_least_busy_selection_even_on_fixed_agent_route
cargo test -p botbook-store configured_route_wake_survives_reopen_without_recording_attempt
cargo test -p botbook-daemon routing::tests
cargo test -p botbook-api usage_routes_require_admin_and_expose_observations_without_conversation_content

# Run every mandatory format, lint, workspace test, dependency and process check.
sh scripts/check-core.sh
python3 scripts/smoke-quota-fallback.py

printf '%s\n' 'COULD NOT TEST: live Claude/Codex subscription quota signals and real account responses (no authorized model requests or provider expiry metadata).'
printf '%s\n' 'COULD NOT TEST: local inference on destination hardware/GPU and physical TrueNAS resource limits.'
printf '%s\n' 'PARTIAL: configured UTC route windows now persist the exact next opening as a durable wake time; there is no separate user-visible window-wake ping or cheapest-model selection.'
printf '%s\n' 'NOT DONE: F2 still lacks local-model installation and enforced GPU/resource caps, cheapest-model defaults, percent/EUR usage observations, a demand-estimating weekly planner, login-expiry alerts, and optional bot containers.'
printf '%s\n' 'NOT DONE: internal F2 requirements remain; this gate intentionally exits nonzero until they are implemented and verified.'
exit 1
