#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-telegram-rich-blocks.sh [--check-only|--run]

Focused contract gate for the pure Telegram rich-message payload formatter.
It does not contact Telegram, resolve artifact IDs, or activate the channel.
EOF
}

selectors='
telegram_rich_renderer_uses_shared_accessible_fallback_for_each_block_kind
telegram_rich_renderer_splits_fallback_on_utf16_boundaries
telegram_rich_renderer_keeps_text_literal_and_does_not_resolve_artifacts
telegram_rich_renderer_is_deterministic_and_bounded_at_core_message_limit
'

check_selectors() {
    printf '%s' "$selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! grep -Fq "fn $selector(" crates/channels/src/telegram_rich.rs; then
            printf 'MISSING: %s\n' "$selector" >&2
            exit 1
        fi
    done
}

run_selectors() {
    printf '%s' "$selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        cargo test -p botbook-channels "$selector"
    done
}

case "${1:---run}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-only)
        check_selectors
        printf '%s\n' 'PASS: all four Telegram rich-block adapter selectors are present; Cargo was not invoked.'
        ;;
    --run)
        check_selectors
        run_selectors
        printf '%s\n' 'PASS: pure Telegram rich-block payload selectors passed; network delivery and F5 extension smoke remain NOT DONE / COULD NOT TEST.'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
