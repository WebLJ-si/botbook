#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
mkdir "$tmp/bin"
real_rg="$(command -v rg)"
cat >"$tmp/bin/cargo" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >>"$CARGO_LOG"
exit 91
EOF
cat >"$tmp/bin/rg" <<'EOF'
#!/bin/sh
if [ "${FAIL_SELECTOR:-0}" = 1 ]; then
    case "$*" in
        *fingerprint_format_and_current_admin_are_revalidated*) exit 1 ;;
    esac
fi
if [ "${FAIL_AUDIT_ROLLBACK:-0}" = 1 ]; then
    case "$*" in
        *audit_failure_rolls_back_enrollment_rotation_and_revocation*) exit 1 ;;
    esac
fi
if [ "${FAIL_MIGRATION:-0}" = 1 ]; then
    case "$*" in
        *'SCHEMA_VERSION: i64 = 41'*) exit 1 ;;
    esac
fi
if [ "${FAIL_LOCAL_DISCLAIMER:-0}" = 1 ]; then
    case "$*" in
        *'neither migration is globally integrated'*) exit 1 ;;
    esac
fi
exec "$REAL_RG" "$@"
EOF
chmod +x "$tmp/bin/cargo" "$tmp/bin/rg"
export PATH="$tmp/bin:$PATH" CARGO_LOG="$tmp/cargo.log" REAL_RG="$real_rg"

help="$(sh scripts/gate-f5-node-certificates.sh --help)"
printf '%s\n' "$help" | grep -q 'PROVISIONAL: branch-local migrations040–041/schema41 only'
printf '%s\n' "$help" | grep -q 'NOT DONE: integrated migration renumbering/loader/lineage guard'
printf '%s\n' "$help" | grep -q 'PARTIAL: a separate branch verifies loopback mTLS'
printf '%s\n' "$help" | grep -q 'COULD NOT TEST: supported-host deployment'
check="$(BOTBOOK_F5_NODE_GATE_META_TEST=1 sh scripts/gate-f5-node-certificates.sh --check-selectors)"
printf '%s\n' "$check" | grep -q 'PASS: all seven focused selectors are present.'
printf '%s\n' "$check" | grep -q 'PASS: provisional migration041/schema41 filename, PRAGMA, loader, guard, reset selector/fixture and docs agree.'
printf '%s\n' "$check" | grep -q 'PASS: synthetic version/loader/guard/reset/disclaimer mismatches are rejected.'
printf '%s\n' "$check" | grep -q 'PASS: branch-local schema41/migration041/reset preflight passed; sibling migrations remain unchecked.'
printf '%s\n' "$check" | grep -q 'PROVISIONAL: branch-local migrations040–041/schema41 only'
printf '%s\n' "$check" | grep -q 'NOT DONE: integrated migration renumbering/loader/lineage guard'
printf '%s\n' "$check" | grep -q 'PARTIAL: a separate branch verifies loopback mTLS'
printf '%s\n' "$check" | grep -q 'COULD NOT TEST: supported-host deployment'
if [ -e "$CARGO_LOG" ]; then
    echo 'selector preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_SELECTOR=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/missing.out" 2>&1; then
    echo 'missing-selector fixture unexpectedly passed' >&2
    exit 1
fi
grep -q 'missing focused-test selector: fingerprint_format_and_current_admin_are_revalidated' "$tmp/missing.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'missing-selector preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_AUDIT_ROLLBACK=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/audit.out" 2>&1; then
    echo 'missing audit rollback selector fixture unexpectedly passed' >&2
    exit 1
fi
grep -q 'missing focused-test selector: audit_failure_rolls_back_enrollment_rotation_and_revocation' "$tmp/audit.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'missing audit rollback selector preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_MIGRATION=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/migration.out" 2>&1; then
    echo 'missing migration/schema expectation unexpectedly passed' >&2
    exit 1
fi
grep -q 'missing schema/migration preflight expectation: store schema version 41' "$tmp/migration.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'migration preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_LOCAL_DISCLAIMER=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/provisional.out" 2>&1; then
    echo 'missing branch-local provisional disclaimer unexpectedly passed' >&2
    exit 1
fi
grep -q 'missing schema/migration preflight expectation: migration040/041 are explicitly provisional/local' "$tmp/provisional.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'lineage disclaimer preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

echo 'PASS: fake-Cargo meta-test passed (help, local schema/migration preflight, missing-selector/audit/expectation/disclaimer fail-closed, no Cargo invocation).'
