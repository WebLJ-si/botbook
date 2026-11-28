#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
temp=$(mktemp -d "${TMPDIR:-/tmp}/f4-gate-test.XXXXXX")
cleanup() { python3 -c 'import shutil,sys; shutil.rmtree(sys.argv[1])' "$temp"; }
trap cleanup EXIT HUP INT TERM
mkdir -p "$temp/bin"
cat > "$temp/bin/cargo" <<'FAKE_CARGO'
#!/bin/sh
printf invoked > "$F4_FAKE_CARGO_MARKER"
exit 97
FAKE_CARGO
chmod +x "$temp/bin/cargo"
export PATH="$temp/bin:$PATH"
export F4_FAKE_CARGO_MARKER="$temp/cargo-invoked"
export F4_GATE_REPO_ROOT="$root"

sh "$root/scripts/gate-f4.sh" --help >/dev/null
sh "$root/scripts/gate-f4.sh" --check-only >/dev/null
[ ! -e "$F4_FAKE_CARGO_MARKER" ]

mkdir -p "$temp/fixture"
cp -R "$root/scripts" "$root/crates" "$root/docs" "$root/Dockerfile" "$temp/fixture/"
sed 's/schedule_is_default_off_durable_idempotent_and_posts_completion_to_room/scheduled_task_selector_removed/' \
    "$root/crates/store/src/schedules.rs" > "$temp/fixture/crates/store/src/schedules.rs"
if F4_GATE_REPO_ROOT="$temp/fixture" sh "$temp/fixture/scripts/gate-f4.sh" --check-only >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing schedule selector unexpectedly passed preflight.' >&2
    exit 1
fi
[ ! -e "$F4_FAKE_CARGO_MARKER" ]
cp "$root/crates/store/src/schedules.rs" "$temp/fixture/crates/store/src/schedules.rs"
sed 's/webhook_hmac_binds_exact_raw_body_and_timestamp/webhook_hmac_selector_removed/' \
    "$root/crates/store/src/webhooks.rs" > "$temp/fixture/crates/store/src/webhooks.rs"
if F4_GATE_REPO_ROOT="$temp/fixture" sh "$temp/fixture/scripts/gate-f4.sh" --check-only >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing signed-webhook selector unexpectedly passed preflight.' >&2
    exit 1
fi
[ ! -e "$F4_FAKE_CARGO_MARKER" ]
cp "$root/crates/store/src/webhooks.rs" "$temp/fixture/crates/store/src/webhooks.rs"
sed 's/lifecycle_records_have_fixed_bounded_schema/lifecycle_schema_selector_removed/' \
    "$root/crates/daemon/src/lifecycle_log.rs" > "$temp/fixture/crates/daemon/src/lifecycle_log.rs"
if F4_GATE_REPO_ROOT="$temp/fixture" sh "$temp/fixture/scripts/gate-f4.sh" --check-only >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing structured-log selector unexpectedly passed preflight.' >&2
    exit 1
fi
[ ! -e "$F4_FAKE_CARGO_MARKER" ]
cp "$root/crates/daemon/src/lifecycle_log.rs" "$temp/fixture/crates/daemon/src/lifecycle_log.rs"
sed 's/bounded_host_tool_turn_budget_is_durable_and_stops_before_extra_side_effect/host_tool_budget_selector_removed/' \
    "$root/crates/daemon/src/lib.rs" > "$temp/fixture/crates/daemon/src/lib.rs"
if F4_GATE_REPO_ROOT="$temp/fixture" sh "$temp/fixture/scripts/gate-f4.sh" --check-only >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing bounded-loop selector unexpectedly passed preflight.' >&2
    exit 1
fi
[ ! -e "$F4_FAKE_CARGO_MARKER" ]
cp "$root/crates/daemon/src/lib.rs" "$temp/fixture/crates/daemon/src/lib.rs"
sed 's/tool_request_rejects_more_than_eight_observations_before_serializing_history/openai_bounds_selector_removed/' \
    "$root/crates/drivers/src/openai_endpoint.rs" > "$temp/fixture/crates/drivers/src/openai_endpoint.rs"
if F4_GATE_REPO_ROOT="$temp/fixture" sh "$temp/fixture/scripts/gate-f4.sh" --check-only >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing OpenAI bounds selector unexpectedly passed preflight.' >&2
    exit 1
fi
[ ! -e "$F4_FAKE_CARGO_MARKER" ]
cp "$root/crates/drivers/src/openai_endpoint.rs" "$temp/fixture/crates/drivers/src/openai_endpoint.rs"
sed 's/dashboard_refresh_streams_are_bounded_per_process/dashboard_refresh_selector_removed/' \
    "$root/crates/api/src/dashboard.rs" > "$temp/fixture/crates/api/src/dashboard.rs"
if F4_GATE_REPO_ROOT="$temp/fixture" sh "$temp/fixture/scripts/gate-f4.sh" --check-only >/dev/null 2>&1; then
    printf '%s\n' 'FAIL: missing selector unexpectedly passed preflight.' >&2
    exit 1
fi
[ ! -e "$F4_FAKE_CARGO_MARKER" ]

set +e
F4_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4.sh" >"$temp/run.out" 2>&1
result=$?
set -e
[ "$result" -eq 97 ] || { cat "$temp/run.out" >&2; printf 'FAIL: expected fake Cargo exit 97, got %s.\n' "$result" >&2; exit 1; }
[ -e "$F4_FAKE_CARGO_MARKER" ]
printf '%s\n' 'PASS: help/check-only avoid Cargo, missing selectors fail closed, and full mode reaches Cargo only after preflight.'
