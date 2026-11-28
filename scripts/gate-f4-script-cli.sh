#!/bin/sh
set -eu

check_selectors() {
    grep -Fq 'fn task_list_cli_options_are_bounded_and_strict' crates/daemon/src/serverctl.rs
    grep -Fq 'fn task_event_cli_cursor_is_nonnegative_and_strict' crates/daemon/src/serverctl.rs
    grep -Fq 'fn script_commands_are_documented_in_both_help_catalogs' crates/daemon/src/serverctl.rs
    grep -Fq 'fn event_data_truncation_is_bounded_and_preserves_utf8' crates/daemon/src/serverctl.rs
    echo "PASS: four script CLI regression selectors are present"
}

case "${1:-}" in
    --help)
        echo "Usage: scripts/gate-f4-script-cli.sh --check-selectors | --run"
        ;;
    --check-selectors)
        check_selectors
        ;;
    --run)
        check_selectors
        cargo test -p botbook-daemon --bin serverctl script_cli_tests
        ;;
    *)
        echo "Refusing to run Cargo without explicit --run" >&2
        exit 2
        ;;
esac
