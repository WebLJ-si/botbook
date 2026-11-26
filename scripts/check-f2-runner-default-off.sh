#!/bin/sh
set -eu

mode=${1:---check}
source_root=${2:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

usage() {
    cat <<'EOF'
Usage: scripts/check-f2-runner-default-off.sh [--help|--check] [SOURCE_ROOT]

Static check only. Confirms that Botbook API/daemon code does not consume a
runner control type and that known process-launch surfaces contain no direct
Docker privilege/socket/mount or runner credential injection knobs. This does
not prove host isolation, effective limits, or safety of a future broker.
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

required_files='
crates/core/src/runner_lease.rs
crates/api/src/lib.rs
crates/daemon/src/lib.rs
crates/daemon/src/main.rs
crates/drivers/src/runtime.rs
crates/drivers/src/cli_runner.rs
crates/drivers/src/acp.rs
'
for relative in $required_files; do
    if [ ! -f "$source_root/$relative" ]; then
        printf 'MISSING: expected process/config surface %s\n' "$relative" >&2
        exit 1
    fi
done

reject_matches() {
    pattern=$1
    label=$2
    shift 2
    if rg -n -e "$pattern" "$@"; then
        printf 'FORBIDDEN: %s; runner remains disabled.\n' "$label" >&2
        return 1
    fi
}

if rg -n -e 'Runner(Config|Status|StartRequest|Broker|CapabilityClaims|SignedRunnerCapability|Lease(StartRequest|LedgerEntry|Command|State))' \
    "$source_root/crates/api/src" "$source_root/crates/daemon/src"; then
    printf '%s\n' 'FORBIDDEN: API/daemon runner control wiring exists; review before enabling.' >&2
    exit 1
fi

launch_surfaces="$source_root/crates/daemon/src/main.rs $source_root/crates/daemon/src/lib.rs $source_root/crates/drivers/src/runtime.rs $source_root/crates/drivers/src/cli_runner.rs $source_root/crates/drivers/src/acp.rs"
# These exact dangerous spellings are checked only in the current production
# launch surfaces. The broader no-wiring check above protects future runner APIs.
for file in $launch_surfaces; do
    reject_matches 'docker\.sock|/var/run/docker|--privileged|SYS_ADMIN|--cap-add|--device|--mount|--volume|--network([=[:space:]]+)host|docker[[:space:]]+run|podman[[:space:]]+run|Command::new\([^)]*(docker|podman)' \
        'direct container-engine privilege, host mount, or invocation' "$file" || exit 1
    reject_matches 'DOCKER_(HOST|CONTEXT|AUTH_CONFIG|CONFIG)|(BOTBOOK_)?RUNNER_[A-Z_]*(TOKEN|KEY|SECRET|CAPABILITY)' \
        'container or runner credential/endpoint environment injection' "$file" || exit 1
done

printf '%s\n' 'PASS: no daemon/API runner control wiring or listed container privilege/credential knobs found.'
printf '%s\n' 'LIMIT: static absence checks do not prove host isolation or effective resource enforcement.'
