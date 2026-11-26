#!/bin/sh
set -eu
repo=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT HUP INT TERM
mkdir -p "$temporary/scripts" "$temporary/bin" "$temporary/crates/store/src" "$temporary/crates/api/src"
cp "$repo/scripts/gate-f4-inefficiency.sh" "$temporary/scripts/"
cat >"$temporary/bin/cargo" <<'EOF'
#!/bin/sh
touch "${CARGO_CALLED_MARKER:?}"
exit 0
EOF
chmod +x "$temporary/bin/cargo"
cat >"$temporary/crates/store/src/inefficiency.rs" <<'EOF'
fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {}
fn inefficiency_flags_synthetic_repeating_agent_without_stopping() {}
fn near_identical_agent_messages_are_reported_without_content() {}
fn ping_pong_thread_is_reported_without_changing_task_state() {}
fn poor_usage_to_progress_flags_only_relative_provider_reported_outliers() {}
fn no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions() {}
EOF
cat >"$temporary/crates/api/src/usage.rs" <<'EOF'
fn inefficiency_report_is_admin_only_and_never_exposes_task_content() {}
EOF

marker="$temporary/cargo-called"
if ! BOTBOOK_ROOT="$temporary" CARGO_CALLED_MARKER="$marker" PATH="$temporary/bin:$PATH" \
    sh "$temporary/scripts/gate-f4-inefficiency.sh" --check-selectors; then
    printf '%s\n' 'FAIL: valid detector selectors were rejected.' >&2
    exit 1
fi
if [ -e "$marker" ]; then
    printf '%s\n' 'FAIL: selector-only mode invoked Cargo.' >&2
    exit 1
fi
rm "$temporary/crates/store/src/inefficiency.rs"
cat >"$temporary/crates/store/src/inefficiency.rs" <<'EOF'
fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {}
fn inefficiency_flags_synthetic_repeating_agent_without_stopping() {}
fn near_identical_agent_messages_are_reported_without_content() {}
fn ping_pong_thread_is_reported_without_changing_task_state() {}
fn poor_usage_to_progress_flags_only_relative_provider_reported_outliers() {}
EOF
if BOTBOOK_ROOT="$temporary" CARGO_CALLED_MARKER="$marker" PATH="$temporary/bin:$PATH" \
    sh "$temporary/scripts/gate-f4-inefficiency.sh" --check-selectors >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing no-progress selector was accepted.' >&2
    exit 1
fi
if [ -e "$marker" ]; then
    printf '%s\n' 'FAIL: missing-selector preflight invoked Cargo.' >&2
    exit 1
fi
printf '%s\n' 'PASS: detector selector preflight is no-Cargo and fails closed.'
