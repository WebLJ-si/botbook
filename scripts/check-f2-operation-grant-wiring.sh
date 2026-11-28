#!/bin/sh
set -eu

mode=${1:---check}
source_root=${2:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

usage() {
    cat <<'EOF'
Usage: scripts/check-f2-operation-grant-wiring.sh [--help|--check] [SOURCE_ROOT]

Static source guard only. Requires the operation-grant contract in core and
rejects references from API, daemon, or driver/launcher Rust source. Documentation
and standalone test directories are outside the scan. This does not prove runtime
authority or isolation and does not invoke Cargo.
EOF
}

case "$mode" in
    --help|-h) usage; exit 0 ;;
    --check) ;;
    *) usage >&2; exit 2 ;;
esac

command -v rg >/dev/null 2>&1 || {
    printf '%s\n' 'rg is required for the static source check.' >&2
    exit 2
}

core="$source_root/crates/core/src/runner_lease.rs"
for definition in \
    'pub enum RunnerLeaseOperation' \
    'pub struct RunnerLeaseOperationContext' \
    'pub struct RunnerLeaseOperationClaims' \
    'pub struct SignedRunnerLeaseOperationGrant'; do
    if [ ! -f "$core" ] || ! rg -Fq "$definition" "$core"; then
        printf 'MISSING: expected core contract definition: %s\n' "$definition" >&2
        exit 1
    fi
done

for relative in crates/api/src crates/daemon/src crates/drivers/src; do
    if [ ! -d "$source_root/$relative" ] || ! rg --files "$source_root/$relative" | rg -q '\.rs$'; then
        printf 'MISSING: expected production source tree: %s\n' "$relative" >&2
        exit 1
    fi
done

if rg -n -w 'RunnerLeaseOperation|RunnerLeaseOperationContext|RunnerLeaseOperationClaims|SignedRunnerLeaseOperationGrant' \
    "$source_root/crates/api/src" "$source_root/crates/daemon/src" "$source_root/crates/drivers/src"; then
    printf '%s\n' 'FORBIDDEN: operation-grant contract is wired into API/daemon/driver source.' >&2
    exit 1
fi

printf '%s\n' 'PASS: core operation-grant definitions exist and API/daemon/driver source has no references.'
printf '%s\n' 'LIMIT: static source guard does not prove independent authority, runtime isolation, or future host enforcement.'
