#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/botbook-gate-f5.XXXXXX")
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

make_fixture() {
    fixture_root=$1
    mkdir -p \
        "$fixture_root/scripts" \
        "$fixture_root/crates/core/src" \
        "$fixture_root/crates/store/src" \
        "$fixture_root/crates/api/src" \
        "$fixture_root/crates/channels/src"
    cp "$ROOT/scripts/gate-f5.sh" \
       "$ROOT/scripts/gate-f5-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-slack-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-discord-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-telegram-rich-blocks.sh" \
       "$ROOT/scripts/check-core.sh" "$fixture_root/scripts/"
    cp "$ROOT/crates/core/src/rich_blocks.rs" "$fixture_root/crates/core/src/"
    cp "$ROOT/crates/store/src/collaboration.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/routes.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/lib.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/api/src/collaboration.rs" "$fixture_root/crates/api/src/"
    cp "$ROOT/crates/channels/src/slack_rich.rs" "$fixture_root/crates/channels/src/"
    cp "$ROOT/crates/channels/src/discord_rich.rs" "$fixture_root/crates/channels/src/"
    cp "$ROOT/crates/channels/src/telegram_rich.rs" "$fixture_root/crates/channels/src/"
    mkdir -p "$fixture_root/crates/channels/tests"
    cp "$ROOT/crates/channels/tests/rich_adapter_contract.rs" \
       "$fixture_root/crates/channels/tests/"
}

mkdir -p "$TMP/bin"
cat > "$TMP/bin/cargo" <<'EOF'
#!/bin/sh
printf '%s\n' invoked >> "$F5_FAKE_CARGO_LOG"
exit 99
EOF
chmod +x "$TMP/bin/cargo"

make_fixture "$TMP/valid"
if ! PATH="$TMP/bin:$PATH" F5_FAKE_CARGO_LOG="$TMP/cargo.log" \
    sh "$TMP/valid/scripts/gate-f5.sh" --check-only >"$TMP/valid.out" 2>&1; then
    cat "$TMP/valid.out" >&2
    printf '%s\n' 'FAIL: valid F5 preflight fixture did not pass' >&2
    exit 1
fi
if [ -e "$TMP/cargo.log" ]; then
    printf '%s\n' 'FAIL: --check-only invoked Cargo' >&2
    exit 1
fi

make_fixture "$TMP/missing"
python3 - "$TMP/missing/crates/channels/src/slack_rich.rs" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
text = path.read_text()
marker = "fn slack_rich_renderer_is_deterministic_and_stays_within_payload_limits("
if marker not in text:
    raise SystemExit("fixture selector marker missing before mutation")
path.write_text(text.replace(marker, "fn removed_selector(", 1))
PY
if PATH="$TMP/bin:$PATH" F5_FAKE_CARGO_LOG="$TMP/cargo.log" \
    sh "$TMP/missing/scripts/gate-f5.sh" --check-only >"$TMP/missing.out" 2>&1; then
    cat "$TMP/missing.out" >&2
    printf '%s\n' 'FAIL: missing focused selector unexpectedly passed' >&2
    exit 1
fi
if ! rg -F -q 'MISSING: slack_rich_renderer_is_deterministic_and_stays_within_payload_limits' "$TMP/missing.out"; then
    cat "$TMP/missing.out" >&2
    printf '%s\n' 'FAIL: missing-selector failure was not reported precisely' >&2
    exit 1
fi
if [ -e "$TMP/cargo.log" ]; then
    printf '%s\n' 'FAIL: failed preflight invoked Cargo' >&2
    exit 1
fi

make_fixture "$TMP/missing-discord-contract"
python3 - "$TMP/missing-discord-contract/crates/channels/tests/rich_adapter_contract.rs" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
text = path.read_text()
marker = "fn both_adapters_keep_image_alt_text_without_artifact_url_resolution("
if marker not in text:
    raise SystemExit("fixture selector marker missing before mutation")
path.write_text(text.replace(marker, "fn removed_selector(", 1))
PY
if PATH="$TMP/bin:$PATH" F5_FAKE_CARGO_LOG="$TMP/cargo.log" \
    sh "$TMP/missing-discord-contract/scripts/gate-f5.sh" --check-only >"$TMP/missing-discord-contract.out" 2>&1; then
    cat "$TMP/missing-discord-contract.out" >&2
    printf '%s\n' 'FAIL: missing Discord shared-contract selector unexpectedly passed' >&2
    exit 1
fi
if ! rg -F -q 'MISSING: both_adapters_keep_image_alt_text_without_artifact_url_resolution' "$TMP/missing-discord-contract.out"; then
    cat "$TMP/missing-discord-contract.out" >&2
    printf '%s\n' 'FAIL: missing Discord contract selector was not reported precisely' >&2
    exit 1
fi
if [ -e "$TMP/cargo.log" ]; then
    printf '%s\n' 'FAIL: failed Discord preflight invoked Cargo' >&2
    exit 1
fi

make_fixture "$TMP/missing-telegram"
python3 - "$TMP/missing-telegram/crates/channels/src/telegram_rich.rs" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
text = path.read_text()
marker = "fn telegram_rich_renderer_keeps_text_literal_and_does_not_resolve_artifacts("
if marker not in text:
    raise SystemExit("fixture Telegram selector marker missing before mutation")
path.write_text(text.replace(marker, "fn removed_selector(", 1))
PY
if PATH="$TMP/bin:$PATH" F5_FAKE_CARGO_LOG="$TMP/cargo.log" \
    sh "$TMP/missing-telegram/scripts/gate-f5.sh" --check-only >"$TMP/missing-telegram.out" 2>&1; then
    cat "$TMP/missing-telegram.out" >&2
    printf '%s\n' 'FAIL: missing Telegram focused selector unexpectedly passed' >&2
    exit 1
fi
if ! rg -F -q 'MISSING: telegram_rich_renderer_keeps_text_literal_and_does_not_resolve_artifacts' "$TMP/missing-telegram.out"; then
    cat "$TMP/missing-telegram.out" >&2
    printf '%s\n' 'FAIL: missing Telegram selector was not reported precisely' >&2
    exit 1
fi
if [ -e "$TMP/cargo.log" ]; then
    printf '%s\n' 'FAIL: failed Telegram preflight invoked Cargo' >&2
    exit 1
fi

printf '%s\n' 'PASS: F5 --check-only never invoked Cargo; missing Slack, Discord contract and Telegram selectors failed closed.'
