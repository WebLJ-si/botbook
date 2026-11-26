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
write_valid_runner_lease() {
    cat > "$tmp/source/crates/core/src/runner_lease.rs" <<'EOF'
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunnerStartRequest {}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundedRunnerStartRequestWire {}
impl RunnerStartRequest {
    pub fn parse_json_frame(frame: &[u8]) -> Result<Self> {
        parse_bounded_runner_start_frame_with(frame, |bounded| {
            serde_json::from_slice::<BoundedRunnerStartRequestWire>(bounded)
        })
    }
}
fn parse_bounded_runner_start_frame_with(
    frame: &[u8],
    deserialize: impl FnOnce(&[u8]) -> Result<RunnerStartRequest>,
) -> Result<RunnerStartRequest> {
    if frame.len() > MAX_RUNNER_START_REQUEST_BYTES {
        return Err(Error::InvalidInput);
    }
    deserialize(frame)
}
pub struct RunnerLeaseStartRequest;
EOF
}

write_valid_runner_lease

PATH="$tmp/bin:$PATH" "$checker" --help >/dev/null
rg -Fq 'sh scripts/check-f2-runner-default-off.sh --check' "$repo_root/scripts/gate-f2.sh"
rg -Fq 'sh scripts/test-check-f2-runner-default-off.sh' "$repo_root/scripts/gate-f2.sh"
PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/clean.out"
rg -q 'LIMIT: static absence checks' "$tmp/clean.out"
[ ! -e "$tmp/cargo-called" ]

cat > "$tmp/source/crates/core/src/runner_lease.rs" <<'EOF'
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerStartRequest {}
EOF
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/unbounded-request.out" 2>&1; then
    printf '%s\n' 'Expected direct runner request deserialization to fail the static check.' >&2
    exit 1
fi
rg -q 'bounded runner request must not expose a direct Deserialize' "$tmp/unbounded-request.out"
[ ! -e "$tmp/cargo-called" ]

write_valid_runner_lease
cat > "$tmp/source/crates/core/src/runner_start_manual.rs" <<'EOF'
impl<'de> Deserialize<'de> for RunnerStartRequest {}
EOF
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/manual-deserialize.out" 2>&1; then
    printf '%s\n' 'Expected a manual public runner request deserializer to fail the static check.' >&2
    exit 1
fi
rg -q 'manual Deserialize implementation' "$tmp/manual-deserialize.out"
rm "$tmp/source/crates/core/src/runner_start_manual.rs"
[ ! -e "$tmp/cargo-called" ]

cat > "$tmp/source/crates/core/src/runner_start_manual.rs" <<'EOF'
impl<'de> Deserialize<'de> for crate::runner_lease::RunnerStartRequest {}
EOF
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/qualified-manual-deserialize.out" 2>&1; then
    printf '%s\n' 'Expected a qualified manual runner request deserializer to fail the static check.' >&2
    exit 1
fi
rg -q 'manual Deserialize implementation' "$tmp/qualified-manual-deserialize.out"
rm "$tmp/source/crates/core/src/runner_start_manual.rs"
[ ! -e "$tmp/cargo-called" ]

cat > "$tmp/source/crates/core/src/runner_lease.rs" <<'EOF'
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunnerStartRequest {}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundedRunnerStartRequestWire {}
impl RunnerStartRequest {
    pub fn parse_json_frame(frame: &[u8]) -> Result<Self> {
        // BoundedRunnerStartRequestWire is mentioned here but is never decoded.
        parse_bounded_runner_start_frame_with(frame, |_| Ok(()))
    }
}
fn parse_bounded_runner_start_frame_with(
    frame: &[u8],
    deserialize: impl FnOnce(&[u8]) -> Result<RunnerStartRequest>,
) -> Result<RunnerStartRequest> {
    if frame.len() > MAX_RUNNER_START_REQUEST_BYTES {
        return Err(Error::InvalidInput);
    }
    deserialize(frame)
}
EOF
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/comment-wire.out" 2>&1; then
    printf '%s\n' 'Expected a comment-only wire-type mention to fail the static check.' >&2
    exit 1
fi
rg -q 'public parser must decode the private wire type' "$tmp/comment-wire.out"
[ ! -e "$tmp/cargo-called" ]

cat > "$tmp/source/crates/core/src/runner_lease.rs" <<'EOF'
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunnerStartRequest {}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundedRunnerStartRequestWire {}
impl RunnerStartRequest {
    pub fn parse_json_frame(frame: &[u8]) -> Result<Self> {
        parse_bounded_runner_start_frame_with(frame, |bounded| {
            serde_json::from_slice::<BoundedRunnerStartRequestWire>(bounded)
        })
    }
}
fn parse_bounded_runner_start_frame_with(
    frame: &[u8],
    deserialize: impl FnOnce(&[u8]) -> Result<RunnerStartRequest>,
) -> Result<RunnerStartRequest> {
    deserialize(frame)
}
EOF
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/missing-bound.out" 2>&1; then
    printf '%s\n' 'Expected decoding without a prior frame bound to fail the static check.' >&2
    exit 1
fi
rg -q 'reject oversized frames before invoking' "$tmp/missing-bound.out"
[ ! -e "$tmp/cargo-called" ]

cat > "$tmp/source/crates/core/src/runner_lease.rs" <<'EOF'
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunnerStartRequest {}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundedRunnerStartRequestWire {}
impl RunnerStartRequest {
    pub fn parse_json_frame(frame: &[u8]) -> Result<Self> {
        parse_bounded_runner_start_frame_with(frame, |bounded| {
            serde_json::from_slice::<BoundedRunnerStartRequestWire>(bounded)
        })
    }
}
fn parse_bounded_runner_start_frame_with(
    frame: &[u8],
    deserialize: impl FnOnce(&[u8]) -> Result<RunnerStartRequest>,
) -> Result<RunnerStartRequest> {
    deserialize(frame)
}
fn unrelated_later_function(frame: &[u8]) -> Result<RunnerStartRequest> {
    if frame.len() > MAX_RUNNER_START_REQUEST_BYTES {
        return Err(Error::InvalidInput);
    }
    deserialize(frame)
}
EOF
if PATH="$tmp/bin:$PATH" "$checker" --check "$tmp/source" > "$tmp/later-function.out" 2>&1; then
    printf '%s\n' 'Expected an unbounded helper to fail even when a later function contains the size check.' >&2
    exit 1
fi
rg -q 'reject oversized frames before invoking' "$tmp/later-function.out"
[ ! -e "$tmp/cargo-called" ]

write_valid_runner_lease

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
