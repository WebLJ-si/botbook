#!/bin/sh
# Exercises publish-ghcr.sh in a throwaway repository with stand-in docker, gh and checks.
set -eu
repo=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT HUP INT TERM
mkdir -p "$temporary/bin" "$temporary/repo/scripts"
cp "$repo/scripts/publish-ghcr.sh" "$temporary/repo/scripts/"
printf '%s\n' 'echo checks >>"$CALLS"' 'exit "${CHECKS_EXIT:-0}"' >"$temporary/repo/scripts/check-core.sh"
printf '%s\n' '#!/bin/sh' 'echo "docker $*" >>"$CALLS"' 'case "$1" in buildx) exit "${BUILD_EXIT:-0}" ;; esac' >"$temporary/bin/docker"
printf '%s\n' '#!/bin/sh' 'echo stand-in' >"$temporary/bin/gh"
chmod +x "$temporary/bin/docker" "$temporary/bin/gh"
export PATH="$temporary/bin:$PATH" CALLS="$temporary/calls" BOTBOOK_IMAGE=registry.test:5000/botbook:latest
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
cd "$temporary/repo"
git init -q
git add .
git -c user.name=test -c user.email=test@example.invalid commit -qm fixture
sha=$(git rev-parse --short=7 HEAD)

fail() {
    printf 'FAIL: %s\n' "$1" >&2
    exit 1
}
run() {
    : >"$CALLS"
    sh scripts/publish-ghcr.sh >"$temporary/output" 2>&1
}

run || fail 'a clean, passing tree was not published'
grep -Fq -- "-t registry.test:5000/botbook:latest -t registry.test:5000/botbook:sha-$sha --push" "$CALLS" ||
    fail 'the image was not tagged with the commit'
[ "$(head -n 1 "$CALLS")" = checks ] || fail 'the checks did not run first'
[ "$(tail -n 1 "$CALLS")" = 'docker logout ghcr.io' ] || fail 'the registry sign-in was kept'

if BUILD_EXIT=1 run; then fail 'a failed build was reported as published'; fi
[ "$(tail -n 1 "$CALLS")" = 'docker logout ghcr.io' ] || fail 'the sign-in was kept after a failed build'

if CHECKS_EXIT=1 run; then fail 'a failing check was published'; fi
if grep -q docker "$CALLS"; then fail 'docker ran after a failing check'; fi

: >untracked
if run; then fail 'a dirty tree was published'; fi
if [ -s "$CALLS" ]; then fail 'a dirty tree got past the first step'; fi

printf '%s\n' 'PASS: publishing needs a clean, passing tree, tags the commit and signs out.'
