#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
mkdir "$tmp/bin"
real_grep="$(command -v grep)"
cat >"$tmp/bin/cargo" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >>"$CARGO_LOG"
exit 91
EOF
cat >"$tmp/bin/grep" <<'EOF'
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
        *'SCHEMA_VERSION: i64 = 43'*) exit 1 ;;
    esac
fi
if [ "${FAIL_LOCAL_DISCLAIMER:-0}" = 1 ]; then
    case "$*" in
        *'Neither `042` nor `043` is globally integrated across F4/main'*) exit 1 ;;
    esac
fi
exec "$REAL_GREP" "$@"
EOF
chmod +x "$tmp/bin/cargo" "$tmp/bin/grep"
export PATH="$tmp/bin:$PATH" CARGO_LOG="$tmp/cargo.log" REAL_GREP="$real_grep"

help="$(sh scripts/gate-f5-node-certificates.sh --help)"
printf '%s\n' "$help" | grep -Fq 'UNIFIED F5 STACK: migrations040–043/schema43 within F5; F4/F2 cross-phase integration remains separate.'
printf '%s\n' "$help" | grep -Fq 'NOT DONE: F4/F2 cross-phase migration integration'
printf '%s\n' "$help" | grep -Fq 'PARTIAL: loopback mTLS and task-bound artifact handoff'
printf '%s\n' "$help" | grep -Fq 'COULD NOT TEST: supported-host deployment'
check="$(BOTBOOK_F5_NODE_GATE_META_TEST=1 sh scripts/gate-f5-node-certificates.sh --check-selectors)"
printf '%s\n' "$check" | grep -Fq 'PASS: all seven focused selectors are present.'
printf '%s\n' "$check" | grep -Fq 'PASS: unified F5 migration042–043/schema43 filenames, PRAGMAs, SCHEMA_VERSION, loader, guard, reset selector/fixture and docs agree.'
printf '%s\n' "$check" | grep -Fq 'PASS: synthetic version/loader/guard/reset/disclaimer mismatches are rejected.'
printf '%s\n' "$check" | grep -Fq 'PASS: unified F5 schema43/migration042–043/reset preflight passed; F4/F2 cross-phase migrations remain separate.'
printf '%s\n' "$check" | grep -Fq 'UNIFIED F5 STACK: migrations040–043/schema43 within F5; F4/F2 cross-phase integration remains separate.'
printf '%s\n' "$check" | grep -Fq 'NOT DONE: F4/F2 cross-phase migration integration'
printf '%s\n' "$check" | grep -Fq 'PARTIAL: loopback mTLS and task-bound artifact handoff'
printf '%s\n' "$check" | grep -Fq 'COULD NOT TEST: supported-host deployment'
if [ -e "$CARGO_LOG" ]; then
    echo 'selector preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_SELECTOR=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/missing.out" 2>&1; then
    echo 'missing-selector fixture unexpectedly passed' >&2
    exit 1
fi
grep -Fq 'missing focused-test selector: fingerprint_format_and_current_admin_are_revalidated' "$tmp/missing.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'missing-selector preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_AUDIT_ROLLBACK=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/audit.out" 2>&1; then
    echo 'missing audit rollback selector fixture unexpectedly passed' >&2
    exit 1
fi
grep -Fq 'missing focused-test selector: audit_failure_rolls_back_enrollment_rotation_and_revocation' "$tmp/audit.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'missing audit rollback selector preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_MIGRATION=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/migration.out" 2>&1; then
    echo 'missing migration/schema expectation unexpectedly passed' >&2
    exit 1
fi
grep -Fq 'missing schema/migration preflight expectation: store schema version 43' "$tmp/migration.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'migration preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

if FAIL_LOCAL_DISCLAIMER=1 sh scripts/gate-f5-node-certificates.sh --check-selectors-internal >"$tmp/provisional.out" 2>&1; then
    echo 'missing cross-phase separation disclaimer unexpectedly passed' >&2
    exit 1
fi
grep -Fq 'missing schema/migration preflight expectation: migration042/043 cross-phase separation' "$tmp/provisional.out"
if [ -e "$CARGO_LOG" ]; then
    echo 'lineage disclaimer preflight unexpectedly invoked Cargo' >&2
    exit 1
fi

echo 'PASS: fake-Cargo meta-test passed (help, schema/migration preflight, missing-selector/audit/expectation/disclaimer fail-closed, no Cargo invocation).'
