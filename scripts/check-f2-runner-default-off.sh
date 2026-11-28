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

runner_core_source="$source_root/crates/core/src/runner_lease.rs"
if ! rg -Uq '#\[derive\(Debug, Clone, PartialEq, Eq, Serialize\)\]\n(?:///[^\n]*\n)*pub struct RunnerStartRequest\b' "$runner_core_source"; then
    printf '%s\n' 'FORBIDDEN: bounded runner request must not expose a direct Deserialize implementation.' >&2
    exit 1
fi
if rg -n -U 'impl[\s\S]{0,300}(?:serde::)?Deserialize(?:<[^>]+>)?[\s\S]{0,120}for\s+(?:[A-Za-z_][A-Za-z0-9_]*::)*RunnerStartRequest\b' "$source_root/crates/core/src"; then
    printf '%s\n' 'FORBIDDEN: RunnerStartRequest has a manual Deserialize implementation in core source.' >&2
    exit 1
fi
if ! rg -Uq '#\[derive\(Debug, Deserialize\)\]\n#\[serde\(deny_unknown_fields\)\]\nstruct BoundedRunnerStartRequestWire\b' "$runner_core_source"; then
    printf '%s\n' 'MISSING: private strict wire type for bounded runner request parsing.' >&2
    exit 1
fi
if ! rg -Uq '(?s:pub fn parse_json_frame\(frame: &\[u8\]\)[^{]*\{\s*parse_bounded_runner_start_frame_with\(frame,\s*\|bounded\|\s*\{\s*serde_json::from_slice::<BoundedRunnerStartRequestWire>)' "$runner_core_source"; then
    printf '%s\n' 'MISSING: public parser must decode the private wire type through the bounded frame helper.' >&2
    exit 1
fi
if ! rg -Uq '(?s:fn parse_bounded_runner_start_frame_with\([^{}]*\)\s*->[^{}]+\{\s*if frame\.len\(\) > MAX_RUNNER_START_REQUEST_BYTES \{[^{}]*return Err\(Error::InvalidInput\);\s*\}[^{}]*deserialize\(frame\))' "$runner_core_source"; then
    printf '%s\n' 'MISSING: the bounded helper must reject oversized frames before invoking its decoder.' >&2
    exit 1
fi

reject_matches() {
    pattern=$1
    label=$2
    shift 2
    if rg -n -e "$pattern" "$@"; then
        printf 'FORBIDDEN: %s; runner remains disabled.\n' "$label" >&2
        return 1
    fi
}

if rg -n -e 'SignedRunnerCapability|ValidatedRunnerStartRequest|Runner(Config|Status|StartRequest|Broker|CapabilityClaims|PolicyId|ResourceClass|NetworkPolicy|Lease(StartRequest|LedgerEntry|Command|State))' \
    "$source_root/crates/api/src" "$source_root/crates/daemon/src"; then
    printf '%s\n' 'FORBIDDEN: API/daemon runner control wiring exists; review before enabling.' >&2
    exit 1
fi

# These exact dangerous spellings are checked only in the current production
# launch surfaces. The broader no-wiring check above protects future runner APIs.
for relative_file in \
    crates/daemon/src/main.rs \
    crates/daemon/src/lib.rs \
    crates/drivers/src/runtime.rs \
    crates/drivers/src/cli_runner.rs \
    crates/drivers/src/acp.rs; do
    file="$source_root/$relative_file"
    reject_matches 'docker\.sock|/var/run/docker|--privileged|SYS_ADMIN|--cap-add|--device|--mount|--volume|--network([=[:space:]]+)host|docker[[:space:]]+run|podman[[:space:]]+run|Command::new\([^)]*(docker|podman)' \
        'direct container-engine privilege, host mount, or invocation' "$file" || exit 1
    reject_matches 'DOCKER_(HOST|CONTEXT|AUTH_CONFIG|CONFIG)|(BOTBOOK_)?RUNNER_[A-Z_]*(TOKEN|KEY|SECRET|CAPABILITY)' \
        'container or runner credential/endpoint environment injection' "$file" || exit 1
done

printf '%s\n' 'PASS: bounded request parsing, no daemon/API runner control wiring, and no listed container privilege/credential knobs found.'
printf '%s\n' 'LIMIT: static absence checks do not prove host isolation or effective resource enforcement.'
