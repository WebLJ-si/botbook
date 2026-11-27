#!/bin/sh
set -eu

botbook_repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
botbook_gate=$botbook_repo_root/scripts/gate-f4-webhook.sh
botbook_tmp_root=$(mktemp -d "${TMPDIR:-/tmp}/botbook-f4-webhook-gate.XXXXXX")
trap 'rm -rf "$botbook_tmp_root"' EXIT HUP INT TERM

fail() {
    printf 'FAIL: %s\n' "$*" >&2
    exit 1
}
assert_contains() {
    case "$1" in
        *"$2"*) ;;
        *) fail "expected output to contain: $2" ;;
    esac
}

sh -n "$botbook_gate" || fail 'gate shell syntax'
sh -n "$0" || fail 'fixture shell syntax'

botbook_marker=$botbook_tmp_root/cargo-was-called
mkdir -p "$botbook_tmp_root/bin"
cat >"$botbook_tmp_root/bin/cargo" <<EOF
#!/bin/sh
touch '$botbook_marker'
exit 0
EOF
chmod +x "$botbook_tmp_root/bin/cargo"

botbook_help=$(PATH="$botbook_tmp_root/bin:$PATH" sh "$botbook_gate" --help)
assert_contains "$botbook_help" 'Verify exact webhook test selectors without invoking Cargo.'
[ ! -e "$botbook_marker" ] || fail '--help invoked Cargo'

PATH="$botbook_tmp_root/bin:$PATH" sh "$botbook_gate" --check-selectors >"$botbook_tmp_root/selector.out"
assert_contains "$(cat "$botbook_tmp_root/selector.out")" \
    'PASS: all signed-webhook test selectors are present.'
[ ! -e "$botbook_marker" ] || fail '--check-selectors invoked Cargo'
printf '%s\n' 'PASS check-only mode never invokes Cargo'

PATH="$botbook_tmp_root/bin:$PATH" BOTBOOK_ROOT="$botbook_repo_root" \
    sh "$botbook_gate" >"$botbook_tmp_root/full.out"
[ -e "$botbook_marker" ] || fail 'full gate did not reach Cargo after a valid selector preflight'
rm -f "$botbook_marker"
printf '%s\n' 'PASS valid selector preflight reaches focused Cargo commands'

botbook_bad_root=$botbook_tmp_root/missing-selector
mkdir -p "$botbook_bad_root/crates/store/src" "$botbook_bad_root/crates/api/src"
cat >"$botbook_bad_root/crates/store/src/webhooks.rs" <<'EOF'
fn signed_webhook_is_disabled_by_default_and_replay_is_idempotent() {}
fn webhook_checks_signature_before_parsing_and_rejects_stale_timestamps() {}
EOF
cat >"$botbook_bad_root/crates/api/src/webhooks.rs" <<'EOF'
async fn public_webhook_route_rejects_bad_signature_before_json_parse() {}
fn webhook_ingress_limit_fails_fast_before_blocking_work() {}
EOF
cat >"$botbook_bad_root/crates/store/src/routes.rs" <<'EOF'
fn migration_22_to_40_restores_route_indexes_and_all_f3_tables() {}
EOF
cat >"$botbook_bad_root/crates/store/src/lib.rs" <<'EOF'
fn f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions() {}
EOF
set +e
BOTBOOK_ROOT="$botbook_bad_root" PATH="$botbook_tmp_root/bin:$PATH" \
    sh "$botbook_gate" >"$botbook_tmp_root/missing.out" 2>&1
botbook_status=$?
set -e
[ "$botbook_status" -eq 1 ] || fail "missing selector should fail with status 1; got $botbook_status"
assert_contains "$(cat "$botbook_tmp_root/missing.out")" \
    'COULD NOT TEST: expected selector webhook_dispatch_failure_rolls_back_message_task_owner_event_and_audit'
[ ! -e "$botbook_marker" ] || fail 'missing-selector path invoked Cargo'
printf '%s\n' 'PASS missing selector fails before Cargo'

printf '%s\n' 'PASS F4 webhook gate fixture'
