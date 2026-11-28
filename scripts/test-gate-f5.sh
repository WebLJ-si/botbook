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
        "$fixture_root/crates/store/migrations" \
        "$fixture_root/crates/api/src" \
        "$fixture_root/crates/channels/src" \
        "$fixture_root/crates/channels/tests" \
        "$fixture_root/crates/daemon/src" \
        "$fixture_root/docs/spikes"
    cp "$ROOT/scripts/gate-f5.sh" \
       "$ROOT/scripts/gate-f5-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-slack-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-discord-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-telegram-rich-blocks.sh" \
       "$ROOT/scripts/gate-f5-discord-interactions.sh" \
       "$ROOT/scripts/gate-f5-remote-desktop.sh" \
       "$ROOT/scripts/gate-f5-node-certificates.sh" \
       "$ROOT/scripts/test-gate-f5-node-certificates.sh" \
       "$ROOT/scripts/gate-f5-node-mtls-transfer.sh" \
       "$ROOT/scripts/gate-f5-mtls-artifact-handoff.sh" \
       "$ROOT/scripts/gate-f5-composio-policy.sh" \
       "$ROOT/scripts/check-f5-node-migration-lineage.py" \
       "$ROOT/scripts/check-core.sh" \
       "$ROOT/scripts/gate-f3.sh" "$fixture_root/scripts/"
    cp "$ROOT/crates/core/src/rich_blocks.rs" "$fixture_root/crates/core/src/"
    cp "$ROOT/crates/core/src/composio.rs" "$fixture_root/crates/core/src/"
    cp "$ROOT/crates/store/src/collaboration.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/routes.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/lib.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/remote_desktop.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/node_certificates.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/src/artifacts.rs" "$fixture_root/crates/store/src/"
    cp "$ROOT/crates/store/migrations/042-approved-node-certificates.sql" \
       "$ROOT/crates/store/migrations/043-remote-artifact-handoff.sql" \
       "$fixture_root/crates/store/migrations/"
    cp "$ROOT/crates/api/src/collaboration.rs" "$fixture_root/crates/api/src/"
    cp "$ROOT/crates/api/src/discord_interactions.rs" "$fixture_root/crates/api/src/"
    cp "$ROOT/crates/api/src/remote_desktop.rs" "$fixture_root/crates/api/src/"
    cp "$ROOT/crates/api/src/node_certificates.rs" "$fixture_root/crates/api/src/"
    cp "$ROOT/crates/channels/src/slack_rich.rs" "$fixture_root/crates/channels/src/"
    cp "$ROOT/crates/channels/src/discord_rich.rs" "$fixture_root/crates/channels/src/"
    cp "$ROOT/crates/channels/src/telegram_rich.rs" "$fixture_root/crates/channels/src/"
    cp "$ROOT/crates/channels/tests/rich_adapter_contract.rs" \
       "$fixture_root/crates/channels/tests/"
    cp "$ROOT/crates/daemon/src/node_transport.rs" "$fixture_root/crates/daemon/src/"
    cp "$ROOT/docs/spikes/f5-node-certificate-fingerprint.md" \
       "$ROOT/docs/spikes/f5-node-mtls-transfer.md" \
       "$ROOT/docs/spikes/f5-mtls-artifact-handoff.md" \
       "$fixture_root/docs/spikes/"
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

assert_missing_fails() {
    case_name=$1
    rel_path=$2
    marker=$3
    expected_msg=$4
    make_fixture "$TMP/$case_name"
    python3 - "$TMP/$case_name/$rel_path" "$marker" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
marker = sys.argv[2]
text = path.read_text()
if marker not in text:
    raise SystemExit(f"fixture selector marker missing before mutation: {marker}")
path.write_text(text.replace(marker, "fn removed_selector(", 1))
PY
    if PATH="$TMP/bin:$PATH" F5_FAKE_CARGO_LOG="$TMP/cargo.log" \
        sh "$TMP/$case_name/scripts/gate-f5.sh" --check-only >"$TMP/$case_name.out" 2>&1; then
        cat "$TMP/$case_name.out" >&2
        printf 'FAIL: missing %s selector unexpectedly passed\n' "$case_name" >&2
        exit 1
    fi
    if ! grep -Fq "$expected_msg" "$TMP/$case_name.out"; then
        cat "$TMP/$case_name.out" >&2
        printf 'FAIL: missing %s selector was not reported precisely\n' "$case_name" >&2
        exit 1
    fi
    if [ -e "$TMP/cargo.log" ]; then
        printf 'FAIL: failed %s preflight invoked Cargo\n' "$case_name" >&2
        exit 1
    fi
}

assert_missing_fails \
    missing-slack \
    crates/channels/src/slack_rich.rs \
    "fn slack_rich_renderer_is_deterministic_and_stays_within_payload_limits(" \
    "MISSING: slack_rich_renderer_is_deterministic_and_stays_within_payload_limits"

assert_missing_fails \
    missing-discord-contract \
    crates/channels/tests/rich_adapter_contract.rs \
    "fn both_adapters_keep_image_alt_text_without_artifact_url_resolution(" \
    "MISSING: both_adapters_keep_image_alt_text_without_artifact_url_resolution"

assert_missing_fails \
    missing-telegram \
    crates/channels/src/telegram_rich.rs \
    "fn telegram_rich_renderer_keeps_text_literal_and_does_not_resolve_artifacts(" \
    "MISSING: telegram_rich_renderer_keeps_text_literal_and_does_not_resolve_artifacts"

assert_missing_fails \
    missing-discord-interactions \
    crates/api/src/discord_interactions.rs \
    "fn valid_signed_command_returns_candidate_without_persistent_side_effects(" \
    "MISSING: valid_signed_command_returns_candidate_without_persistent_side_effects"

assert_missing_fails \
    missing-remote-desktop \
    crates/store/src/remote_desktop.rs \
    "fn current_session_lookup_hides_foreign_requester(" \
    "missing store test selector: current_session_lookup_hides_foreign_requester"

assert_missing_fails \
    missing-composio \
    crates/core/src/composio.rs \
    "fn composio_policy_defaults_to_deny_without_consent(" \
    "MISSING: composio_policy_defaults_to_deny_without_consent"

printf '%s\n' 'PASS: F5 --check-only never invoked Cargo; missing selectors across all composed F5 sub-gates failed closed.'
