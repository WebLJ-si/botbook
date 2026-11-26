#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
checker="$repo_root/scripts/check-f2-runner-default-off.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-f2-runner-default-off.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

mkdir -p "$tmp/bin" \
    "$tmp/source/crates/core/src" \
    "$tmp/source/crates/api/src" \
    "$tmp/source/crates/daemon/src" \
    "$tmp/source/crates/drivers/src"
printf '#!/bin/sh\nprintf invoked > "%s"\n' "$tmp/cargo-called" > "$tmp/bin/cargo"
chmod +x "$tmp/bin/cargo"

for file in \
    crates/core/src/runner_lease.rs \
    crates/api/src/lib.rs \
    crates/daemon/src/lib.rs \
    crates/daemon/src/main.rs \
    crates/drivers/src/runtime.rs \
    crates/drivers/src/cli_runner.rs \
    crates/drivers/src/acp.rs; do
    : > "$tmp/source/$file"
done
printf '%s\n' 'pub struct RunnerLeaseStartRequest;' > "$tmp/source/crates/core/src/runner_lease.rs"

PATH="$tmp/bin:$PATH" "$checker" --help >/dev/null
rg -Fq 'sh scripts/check-f2-runner-default-off.sh --check' "$repo_root/scripts/gate-f2.sh"
rg -Fq 'sh scripts/test-check-f2-runner-default-off.sh' "$repo_root/scripts/gate-f2.sh"
PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/clean.out"
rg -q 'LIMIT: static absence checks' "$tmp/clean.out"
[ ! -e "$tmp/cargo-called" ]

printf '%s\n' 'pub struct RunnerLeaseStartRequest;' > "$tmp/source/crates/daemon/src/lib.rs"
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/wiring.out" 2>&1; then
    printf '%s\n' 'Expected runner API wiring to fail the static check.' >&2
    exit 1
fi
rg -q 'FORBIDDEN: API/daemon runner control wiring' "$tmp/wiring.out"
[ ! -e "$tmp/cargo-called" ]

: > "$tmp/source/crates/daemon/src/lib.rs"
printf '%s\n' 'let socket = "/var/run/docker.sock";' > "$tmp/source/crates/daemon/src/main.rs"
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/socket.out" 2>&1; then
    printf '%s\n' 'Expected direct Docker socket access to fail the static check.' >&2
    exit 1
fi
rg -q 'FORBIDDEN: direct container-engine privilege' "$tmp/socket.out"
[ ! -e "$tmp/cargo-called" ]

: > "$tmp/source/crates/daemon/src/main.rs"
for marker in '--privileged' 'SYS_ADMIN' '--mount=/host:/host' '--volume=/:/host' '--device=/dev/example' 'docker run arbitrary:image command' 'Command::new("docker")'; do
    printf '%s\n' "$marker" > "$tmp/source/crates/drivers/src/runtime.rs"
    if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/launch.out" 2>&1; then
        printf 'Expected launch marker to fail static check: %s\n' "$marker" >&2
        exit 1
    fi
    rg -q 'FORBIDDEN: direct container-engine privilege' "$tmp/launch.out"
    [ ! -e "$tmp/cargo-called" ]
done

printf '%s\n' 'command.env("DOCKER_AUTH_CONFIG", token);' > "$tmp/source/crates/drivers/src/runtime.rs"
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/credential.out" 2>&1; then
    printf '%s\n' 'Expected container credential injection to fail the static check.' >&2
    exit 1
fi
rg -q 'FORBIDDEN: container or runner credential' "$tmp/credential.out"
[ ! -e "$tmp/cargo-called" ]

printf '%s\n' 'PASS: static runner guard catches control wiring, Docker privileges/mounts, and credential injection; fake Cargo was never invoked.'
