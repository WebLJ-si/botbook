#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4-structured-logs.sh [--help | --check-only]

Run focused tests for fixed-schema, content-free daemon lifecycle JSON logs.
No arbitrary event text, IDs, errors, or payload fields are accepted.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify selectors without invoking Cargo.

Run mode requires STRUCTURED_LOG_GATE_MIN_FREE_KB available disk space
(default 5242880 KiB / 5 GiB).
EOF
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) check_only=1 ;;
    "") check_only=0 ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

repo_root=${STRUCTURED_LOG_GATE_REPO_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

check_selector() {
    file=$1
    selector=$2
    if [ ! -f "$repo_root/$file" ] || ! grep -Fq "fn $selector" "$repo_root/$file"; then
        printf 'MISSING SELECTOR: %s (%s)\n' "$selector" "$file" >&2
        return 1
    fi
}

if ! check_selector crates/daemon/src/lifecycle_log.rs lifecycle_records_have_fixed_bounded_schema \
    || ! check_selector crates/daemon/src/lifecycle_log.rs failure_and_worker_events_cannot_include_dynamic_content; then
    printf '%s\n' 'FAIL: structured lifecycle log selector preflight; Cargo was not invoked.' >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    exit 1
fi

if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: both structured lifecycle log selectors are present.'
    printf '%s\n' 'Rust verification: NOT DONE (selector presence only; Cargo was not invoked).'
    exit 0
fi

minimum_kb=${STRUCTURED_LOG_GATE_MIN_FREE_KB:-5242880}
available_kb=$(df -Pk "$repo_root" | awk 'NR == 2 { print $4 }')
case "$available_kb:$minimum_kb" in
    *[!0-9:]*|:*|*:) printf '%s\n' 'FAIL: unable to read numeric free-space threshold.' >&2; exit 2 ;;
esac
if [ "$available_kb" -lt "$minimum_kb" ]; then
    printf 'COULD NOT TEST: %s KiB free is below the %s KiB structured log gate threshold; Cargo was not invoked.\n' "$available_kb" "$minimum_kb" >&2
    exit 1
fi

cd "$repo_root"
cargo test -p botbook-daemon lifecycle_log::tests::lifecycle_records_have_fixed_bounded_schema
cargo test -p botbook-daemon lifecycle_log::tests::failure_and_worker_events_cannot_include_dynamic_content
printf '%s\n' 'PASS: focused structured lifecycle log selectors completed.'
