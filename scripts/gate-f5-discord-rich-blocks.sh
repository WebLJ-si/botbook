#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-discord-rich-blocks.sh [--check-only|--run]

Focused gate for the pure Discord rich-block serializer. This is not the full
F5 gate and does not call Discord. --check-only checks selectors without Cargo.
EOF
}

selectors='
discord_rich_renderer_maps_chart_and_component_blocks_to_bounded_embeds
discord_rich_renderer_keeps_image_alt_text_and_disables_mentions
discord_rich_renderer_groups_embeds_at_aggregate_character_budget
discord_rich_renderer_splits_long_fallback_by_unicode_character_limit
discord_rich_renderer_falls_back_when_embed_exceeds_discord_budget
discord_rich_renderer_rejects_invalid_and_unbounded_domain_values
'

check_selectors() {
    printf '%s' "$selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! rg -F -q "fn $selector(" crates/channels/src/discord_rich.rs; then
            printf 'MISSING: %s\n' "$selector" >&2
            exit 1
        fi
    done
}

case "${1:---run}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-only)
        check_selectors
        printf '%s\n' 'PASS: all six Discord rich-block selectors are present; Cargo was not invoked.'
        ;;
    --run)
        check_selectors
        printf '%s' "$selectors" | while IFS= read -r selector; do
            [ -n "$selector" ] || continue
            cargo test -p botbook-channels "$selector"
        done
        printf '%s\n' 'PASS: pure Discord serializer selectors passed; Discord delivery remains NOT DONE / COULD NOT TEST.'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
