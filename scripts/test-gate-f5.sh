#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

mkdir -p "$TMP/bin" "$TMP/fixture/scripts" "$TMP/fixture/crates/store/src" "$TMP/fixture/crates/api/src"
cp "$ROOT/scripts/gate-f5.sh" "$TMP/fixture/scripts/gate-f5.sh"
cp "$ROOT/scripts/gate-f5-remote-desktop.sh" "$TMP/fixture/scripts/gate-f5-remote-desktop.sh"
cp "$ROOT/crates/store/src/remote_desktop.rs" "$TMP/fixture/crates/store/src/remote_desktop.rs"
cp "$ROOT/crates/api/src/remote_desktop.rs" "$TMP/fixture/crates/api/src/remote_desktop.rs"
cat > "$TMP/bin/cargo" <<EOF
#!/bin/sh
echo invoked >> "$TMP/cargo-invocations"
exit 99
EOF
chmod +x "$TMP/bin/cargo"

PATH="$TMP/bin:$PATH" BOTBOOK_ROOT="$TMP/fixture" sh "$TMP/fixture/scripts/gate-f5.sh" --help >/dev/null
PATH="$TMP/bin:$PATH" BOTBOOK_ROOT="$TMP/fixture" sh "$TMP/fixture/scripts/gate-f5.sh" --check-selectors
[ ! -e "$TMP/cargo-invocations" ] || { echo "preflight invoked Cargo" >&2; exit 1; }

rm "$TMP/fixture/crates/api/src/remote_desktop.rs"
if PATH="$TMP/bin:$PATH" BOTBOOK_ROOT="$TMP/fixture" sh "$TMP/fixture/scripts/gate-f5.sh" --check-selectors >/dev/null 2>&1; then
    echo "preflight accepted a missing API test source" >&2
    exit 1
fi
[ ! -e "$TMP/cargo-invocations" ] || { echo "missing-source preflight invoked Cargo" >&2; exit 1; }

cp "$ROOT/crates/api/src/remote_desktop.rs" "$TMP/fixture/crates/api/src/remote_desktop.rs"
python3 - "$TMP/fixture/crates/store/src/remote_desktop.rs" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
source = path.read_text()
selector = "fn current_session_lookup_hides_foreign_requester("
assert source.count(selector) == 1
path.write_text(source.replace(selector, "fn removed_required_selector(", 1))
PY
if PATH="$TMP/bin:$PATH" BOTBOOK_ROOT="$TMP/fixture" sh "$TMP/fixture/scripts/gate-f5.sh" --check-selectors >/dev/null 2>&1; then
    echo "preflight accepted a missing store test selector" >&2
    exit 1
fi
[ ! -e "$TMP/cargo-invocations" ] || { echo "missing-selector preflight invoked Cargo" >&2; exit 1; }

echo "F5 gate meta-test passed: help/check-only are Cargo-free; missing API source and store selector fail closed."
