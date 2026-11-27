#!/bin/sh
set -eu

usage() {
    cat <<'HELP'
Usage: scripts/gate-f4-dashboard-refresh.sh [--help|--check-only]

Run focused tests for the authenticated, metadata-only dashboard refresh stream.
The stream exposes only a constant invalidation, polls every two seconds, and is
capped at 64 concurrent connections per API process. It does not implement widgets.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify selectors without invoking Cargo.

Run mode requires at least 5 GiB free disk space.
HELP
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) check_only=1 ;;
    "") check_only=0 ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }
root=${DASHBOARD_REFRESH_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require_selector() {
    file=$1 selector=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "fn $selector" "$root/$file"; then
        printf 'MISSING SELECTOR: %s (%s)\n' "$selector" "$file" >&2
        return 1
    fi
}
if ! require_selector crates/store/src/dashboard.rs dashboard_watermark_is_metadata_only_and_filters_shared_task_visibility \
    || ! require_selector crates/api/src/dashboard.rs dashboard_refresh_stream_requires_auth_and_exposes_only_sse \
    || ! require_selector crates/api/src/dashboard.rs dashboard_refresh_streams_are_bounded_per_process; then
    printf '%s\n' 'FAIL: dashboard refresh selector preflight; Cargo was not invoked.' >&2
    exit 1
fi
if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: dashboard refresh selectors are present; Cargo was not invoked.'
    exit 0
fi
available_kb=$(df -Pk "$root" | awk 'NR == 2 { print $4 }')
case "$available_kb" in *[!0-9]*|'') printf '%s\n' 'FAIL: unable to read free disk space.' >&2; exit 2 ;; esac
if [ "$available_kb" -lt 5242880 ]; then
    printf 'COULD NOT TEST: %s KiB free is below 5242880 KiB; Cargo was not invoked.\n' "$available_kb" >&2
    exit 1
fi
cd "$root"
cargo test -p botbook-store dashboard_watermark_is_metadata_only_and_filters_shared_task_visibility
cargo test -p botbook-api dashboard_refresh_stream_requires_auth_and_exposes_only_sse
cargo test -p botbook-api dashboard_refresh_streams_are_bounded_per_process
printf '%s\n' 'PASS: three focused dashboard refresh selectors completed.'
