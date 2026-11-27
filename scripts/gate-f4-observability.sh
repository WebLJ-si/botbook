#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4-observability.sh [--help | --check-only]

Run focused tests for the authenticated, fixed-cardinality process metrics endpoint.
Metric labels are restricted to a fixed HTTP method set, status class, or a fixed
duration bucket; scrape requests are excluded. This gate does not claim dependency,
queue, or resource-saturation coverage.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify required test selectors without invoking Cargo.

Run mode requires OBSERVABILITY_GATE_MIN_FREE_KB available disk space (default
5242880 KiB / 5 GiB).
EOF
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) check_only=1 ;;
    "") check_only=0 ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

repo_root=${OBSERVABILITY_GATE_REPO_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

check_selector() {
    file=$1
    selector=$2
    if [ ! -f "$repo_root/$file" ] || ! grep -Fq "fn $selector" "$repo_root/$file"; then
        printf 'MISSING SELECTOR: %s (%s)\n' "$selector" "$file" >&2
        return 1
    fi
}

if ! check_selector crates/api/src/metrics.rs custom_method_and_status_map_to_fixed_labels \
    || ! check_selector crates/api/src/metrics.rs scrapes_do_not_increment_their_own_counter \
    || ! check_selector crates/api/src/metrics.rs histogram_buckets_are_cumulative_and_include_exact_boundaries \
    || ! check_selector crates/api/src/metrics.rs concurrent_observations_increment_counters_and_histogram \
    || ! check_selector crates/api/src/lib.rs metrics_exposition_is_owner_only_bounded_and_scrapes_are_stable; then
    printf '%s\n' 'FAIL: observability selector preflight; Cargo was not invoked.' >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    exit 1
fi

if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: all five bounded metrics/auth selectors are present.'
    printf '%s\n' 'Rust verification: NOT DONE (selector presence only; Cargo was not invoked).'
    exit 0
fi

minimum_kb=${OBSERVABILITY_GATE_MIN_FREE_KB:-5242880}
available_kb=$(df -Pk "$repo_root" | awk 'NR == 2 { print $4 }')
case "$available_kb:$minimum_kb" in
    *[!0-9:]*|:*|*:) printf '%s\n' 'FAIL: unable to read numeric free-space threshold.' >&2; exit 2 ;;
esac
if [ "$available_kb" -lt "$minimum_kb" ]; then
    printf 'COULD NOT TEST: %s KiB free is below the %s KiB observability gate threshold; Cargo was not invoked.\n' "$available_kb" "$minimum_kb" >&2
    exit 1
fi

cd "$repo_root"
cargo test -p botbook-api custom_method_and_status_map_to_fixed_labels
cargo test -p botbook-api scrapes_do_not_increment_their_own_counter
cargo test -p botbook-api histogram_buckets_are_cumulative_and_include_exact_boundaries
cargo test -p botbook-api concurrent_observations_increment_counters_and_histogram
cargo test -p botbook-api metrics_exposition_is_owner_only_bounded_and_scrapes_are_stable
printf '%s\n' 'PASS: focused observability selectors completed.'
