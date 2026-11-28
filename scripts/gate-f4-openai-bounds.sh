#!/bin/sh
set -eu

check_selectors() {
    grep -Fq 'fn tool_request_rejects_more_than_eight_observations_before_serializing_history' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'fn tool_observations_are_replayed_as_bounded_untrusted_tool_messages' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'fn continuation_replays_finished_send_without_reoffering_send_tool' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'fn tool_turn_rejects_unknown_malformed_multiple_and_oversized_calls' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'fn request_and_response_bounds_apply_before_parsing_or_execution' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'fn collaboration_endpoint_sends_only_fixed_tools_and_parses_one_typed_call' crates/drivers/src/openai_endpoint.rs
    grep -Fq 'fn non_collaboration_tasks_never_receive_tool_schemas' crates/drivers/src/openai_endpoint.rs
    echo "PASS: seven OpenAI endpoint regression selectors are present"
}

case "${1:-}" in
    --help)
        echo "Usage: scripts/gate-f4-openai-bounds.sh --check-selectors | --run"
        ;;
    --check-selectors)
        check_selectors
        ;;
    --run)
        check_selectors
        cargo test -p botbook-drivers tool_request_rejects_more_than_eight_observations_before_serializing_history
        cargo test -p botbook-drivers tool_observations_are_replayed_as_bounded_untrusted_tool_messages
        cargo test -p botbook-drivers continuation_replays_finished_send_without_reoffering_send_tool
        cargo test -p botbook-drivers tool_turn_rejects_unknown_malformed_multiple_and_oversized_calls
        cargo test -p botbook-drivers request_and_response_bounds_apply_before_parsing_or_execution
        cargo test -p botbook-drivers collaboration_endpoint_sends_only_fixed_tools_and_parses_one_typed_call
        cargo test -p botbook-drivers non_collaboration_tasks_never_receive_tool_schemas
        ;;
    *)
        echo "Refusing to run Cargo without explicit --run" >&2
        exit 2
        ;;
esac
