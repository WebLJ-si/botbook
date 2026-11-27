#!/bin/sh
set -eu

check_selectors() {
    rg -q 'fn skill_prompt_context_has_a_strict_serialized_byte_limit' crates/core/src/skills.rs
    rg -q 'fn task_skill_snapshots_are_creator_scoped_immutable_and_replay_safe' crates/store/src/skills.rs
    rg -q 'fn task_skill_prompt_rejects_oversize_snapshot_set' crates/store/src/skills.rs
    rg -q 'fn bounded_prompt_serializes_untrusted_context_as_json_data' crates/drivers/src/acp.rs
    rg -q 'fn organization_without_session_is_structured_stdin_without_execution_authority' crates/drivers/src/cli_runner.rs
    rg -q 'fn cli_rejects_oversized_skill_context_before_launch' crates/drivers/src/cli_runner.rs
    rg -q 'fn skill_snapshots_are_user_data_and_never_change_tool_schemas' crates/drivers/src/openai_endpoint.rs
    rg -q 'fn tool_request_rejects_oversized_skill_snapshot_before_network_io' crates/drivers/src/openai_endpoint.rs
    rg -q 'fn ordinary_endpoint_completion_uses_the_same_untrusted_skill_user_envelope' crates/drivers/src/openai_endpoint.rs
    echo "PASS: nine skill prompt-context regression selectors are present"
}

case "${1:-}" in
    --help)
        echo "Usage: scripts/gate-f4-skill-prompt-context.sh --check-selectors | --run"
        ;;
    --check-selectors)
        check_selectors
        ;;
    --run)
        check_selectors
        cargo test -p botbook-core skill_prompt_context_has_a_strict_serialized_byte_limit
        cargo test -p botbook-store task_skill_snapshots_are_creator_scoped_immutable_and_replay_safe
        cargo test -p botbook-store task_skill_prompt_rejects_oversize_snapshot_set
        cargo test -p botbook-drivers bounded_prompt_serializes_untrusted_context_as_json_data
        cargo test -p botbook-drivers organization_without_session_is_structured_stdin_without_execution_authority
        cargo test -p botbook-drivers cli_rejects_oversized_skill_context_before_launch
        cargo test -p botbook-drivers skill_snapshots_are_user_data_and_never_change_tool_schemas
        cargo test -p botbook-drivers tool_request_rejects_oversized_skill_snapshot_before_network_io
        cargo test -p botbook-drivers ordinary_endpoint_completion_uses_the_same_untrusted_skill_user_envelope
        ;;
    *)
        echo "Refusing to run Cargo without explicit --run" >&2
        exit 2
        ;;
esac
