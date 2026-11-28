#!/bin/sh
set -eu

root=${F4_AGENT_LOOPS_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
cd "$root"

check_selectors() {
    grep -Fq 'pub const MAX_TASK_TOOL_CALLS: usize = 8;' crates/core/src/lib.rs
    grep -Fq 'if calls >= MAX_TASK_TOOL_CALLS' crates/daemon/src/lib.rs
    grep -Fq 'bounded_host_tool_turn_budget_is_durable_and_stops_before_extra_side_effect' crates/daemon/src/lib.rs
    grep -Fq 'history.len() > MAX_TASK_TOOL_CALLS' crates/daemon/src/lib.rs
    grep -Fq 'if sequence >= botbook_core::MAX_TASK_TOOL_CALLS' crates/store/src/tools.rs
    grep -Fq '!(1..=8).contains(&value.max_turns)' crates/store/src/collaboration.rs
    grep -Fq "It does not implement the guide's repeated-run loop." docs/spikes/f4-agent-loops.md
    grep -Fq 'Q23' docs/QUESTIONS.md
    printf '%s\n' 'PASS: bounded persisted host-tool turn-budget selectors are present.'
}

case "${1:-}" in
    --help|-h)
        printf '%s\n' 'Usage: scripts/gate-f4-agent-loops.sh [--help|--check-selectors|--run]' \
            'The checked host-tool cap is not the guide requested repeated task loop.'
        exit 0
        ;;
    --check-selectors)
        check_selectors
        exit 0
        ;;
    --run) ;;
    *) printf '%s\n' 'Unknown option; use --help.' >&2; exit 2 ;;
esac

check_selectors
cargo test -p botbook-daemon bounded_host_tool_turn_budget_is_durable_and_stops_before_extra_side_effect
cargo test -p botbook-store root_turn_budget_limits_future_agents_too
cargo test -p botbook-drivers success_context_is_bounded_stdin_and_claude_has_no_tools
