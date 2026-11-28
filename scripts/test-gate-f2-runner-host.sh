#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
gate=$repo_root/scripts/gate-f2.sh
tmp_root=$(mktemp -d "${TMPDIR:-/tmp}/botbook-f2-gate-host.XXXXXX")
trap 'rm -rf "$tmp_root"' EXIT HUP INT TERM

fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
assert_contains() {
    case "$1" in *"$2"*) ;; *) fail "expected output to contain: $2" ;; esac
}

mkdir -p "$tmp_root/bin"
cat >"$tmp_root/bin/cargo" <<'EOF'
#!/bin/sh
printf 'unexpected Cargo invocation\n' >>"$CARGO_SENTINEL"
exit 99
EOF
chmod +x "$tmp_root/bin/cargo"

export CARGO_SENTINEL=$tmp_root/cargo-was-called
export PATH=$tmp_root/bin:$PATH

sh -n "$gate"
help=$(sh "$gate" --help)
assert_contains "$help" '--check-runner-host'
assert_contains "$help" 'never invokes Cargo'
printf '%s\n' 'PASS gate help documents no-Cargo mode'

output=$(sh "$gate" --check-runner-host 2>&1) || fail "runner-only mode failed: $output"
assert_contains "$output" 'All synthetic cgroup host-checker fixtures passed.'
assert_contains "$output" 'runner remains NOT DONE / COULD NOT TEST.'
[ ! -e "$CARGO_SENTINEL" ] || fail 'runner-only mode invoked Cargo'
printf '%s\n' 'PASS runner-only gate mode never invokes Cargo'

make_incomplete_repo() {
    name=$1 include_checker=$2 include_fixtures=$3
    root=$tmp_root/$name
    mkdir -p "$root/scripts"
    cp "$gate" "$root/scripts/gate-f2.sh"
    if [ "$include_checker" = 1 ]; then
        cp "$repo_root/scripts/check-f2-runner-host.sh" "$root/scripts/check-f2-runner-host.sh"
        chmod +x "$root/scripts/check-f2-runner-host.sh"
    fi
    if [ "$include_fixtures" = 1 ]; then
        cp "$repo_root/scripts/test-f2-runner-host.sh" "$root/scripts/test-f2-runner-host.sh"
        chmod +x "$root/scripts/test-f2-runner-host.sh"
    fi
    printf '%s\n' "$root"
}

missing_checker=$(make_incomplete_repo missing-checker 0 1)
set +e
missing_output=$(sh "$missing_checker/scripts/gate-f2.sh" --check-runner-host 2>&1)
missing_rc=$?
set -e
[ "$missing_rc" -ne 0 ] || fail 'missing checker did not fail closed'
assert_contains "$missing_output" 'required executable scripts/check-f2-runner-host.sh is missing.'
[ ! -e "$CARGO_SENTINEL" ] || fail 'missing-checker path invoked Cargo'
printf '%s\n' 'PASS missing checker fails closed before Cargo'

missing_fixtures=$(make_incomplete_repo missing-fixtures 1 0)
set +e
fixtures_output=$(sh "$missing_fixtures/scripts/gate-f2.sh" --check-runner-host 2>&1)
fixtures_rc=$?
set -e
[ "$fixtures_rc" -ne 0 ] || fail 'missing fixture suite did not fail closed'
assert_contains "$fixtures_output" 'required executable scripts/test-f2-runner-host.sh is missing.'
[ ! -e "$CARGO_SENTINEL" ] || fail 'missing-fixture path invoked Cargo'
printf '%s\n' 'PASS missing fixture suite fails closed before Cargo'

# The ordinary gate must run the fixture suite before its first Cargo command.
ordered_root=$tmp_root/ordered-gate
mkdir -p "$ordered_root"
cp -R "$repo_root/scripts" "$ordered_root/scripts"
cp -R "$repo_root/crates" "$ordered_root/crates"
cat >"$ordered_root/scripts/test-f2-runner-host.sh" <<'EOF'
#!/bin/sh
printf 'fixtures\n' >>"$GATE_ORDER_LOG"
EOF
chmod +x "$ordered_root/scripts/test-f2-runner-host.sh"
cat >"$tmp_root/bin/cargo" <<'EOF'
#!/bin/sh
printf 'cargo\n' >>"$GATE_ORDER_LOG"
exit 99
EOF
chmod +x "$tmp_root/bin/cargo"
export GATE_ORDER_LOG=$tmp_root/gate-order
set +e
sh "$ordered_root/scripts/gate-f2.sh" >"$tmp_root/ordered-output" 2>&1
ordered_rc=$?
set -e
[ "$ordered_rc" -eq 99 ] || fail "ordered gate should stop at fake Cargo with 99, got $ordered_rc"
expected_order=$(printf 'fixtures\ncargo')
actual_order=$(cat "$GATE_ORDER_LOG")
[ "$actual_order" = "$expected_order" ] || fail "ordinary gate did not run fixtures before Cargo: $actual_order"
printf '%s\n' 'PASS ordinary gate runs host fixtures before Cargo'

# A failing fixture suite in the ordinary gate must prevent all Cargo calls.
failing_root=$tmp_root/failing-gate
mkdir -p "$failing_root/scripts"
cp "$gate" "$failing_root/scripts/gate-f2.sh"
cp "$repo_root/scripts/check-f2-runner-host.sh" "$failing_root/scripts/check-f2-runner-host.sh"
chmod +x "$failing_root/scripts/check-f2-runner-host.sh"
cat >"$failing_root/scripts/test-f2-runner-host.sh" <<'EOF'
#!/bin/sh
printf 'fixture-failed\n' >&2
exit 7
EOF
chmod +x "$failing_root/scripts/test-f2-runner-host.sh"
rm -f "$GATE_ORDER_LOG"
set +e
fail_output=$(sh "$failing_root/scripts/gate-f2.sh" 2>&1)
fail_rc=$?
set -e
[ "$fail_rc" -eq 7 ] || fail "failing fixture suite should stop gate with 7, got $fail_rc"
assert_contains "$fail_output" 'fixture-failed'
[ ! -e "$GATE_ORDER_LOG" ] || fail 'normal gate called Cargo after fixture failure'
printf '%s\n' 'PASS failing host fixtures stop ordinary gate before Cargo'

printf '%s\n' 'All F2 runner-gate integration fixtures passed.'
