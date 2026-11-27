#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
mkdir "$tmp/bin"
printf '%s\n' '#!/bin/sh' 'touch "$CARGO_MARKER"' 'exit 99' > "$tmp/bin/cargo"
chmod +x "$tmp/bin/cargo"
export CARGO_MARKER="$tmp/cargo-was-called"
export PATH="$tmp/bin:$PATH"

gate=$root/scripts/gate-f4-context-compaction-design.sh
"$gate" --help >/dev/null
output=$("$gate" --check-only)
printf '%s\n' "$output" | grep -Fq 'PASS: check-only completed without Cargo.'
if "$gate" >"$tmp/default.out" 2>&1; then
    printf '%s\n' 'FAIL: design gate default mode must report the unimplemented requirement.' >&2
    exit 1
fi
grep -Fq 'NOT DONE: automatic context compaction has no implementation selectors' "$tmp/default.out"
if [ -e "$CARGO_MARKER" ]; then
    printf '%s\n' 'FAIL: design-only gate invoked Cargo.' >&2
    exit 1
fi
printf '%s\n' 'PASS: design-gate help/check-only/default status never invoke Cargo and preserve NOT DONE.'
