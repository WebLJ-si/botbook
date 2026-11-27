#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-discord-rich-blocks.sh [--check-only|--run]

Focused conformance gate for the pure Discord rich-message serializer. It does
not contact Discord, resolve artifact URLs, or activate a channel.
EOF
}

module_selectors='
discord_rich_renderer_maps_chart_and_component_blocks_to_bounded_embeds
discord_rich_renderer_keeps_image_alt_text_and_disables_mentions
discord_rich_renderer_groups_embeds_at_aggregate_character_budget
discord_rich_renderer_splits_long_fallback_by_unicode_character_limit
discord_rich_renderer_falls_back_when_embed_exceeds_discord_budget
discord_rich_renderer_rejects_invalid_and_unbounded_domain_values
'
contract_selectors='
both_adapters_preserve_bounded_unicode_fallback
both_adapters_disable_untrusted_mentions
both_adapters_keep_image_alt_text_without_artifact_url_resolution
both_adapters_are_deterministic_and_bounded_at_the_core_message_cap
both_adapters_reject_invalid_shared_contract_values
'

check_selectors() {
    printf '%s' "$module_selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! rg -F -q "fn $selector(" crates/channels/src/discord_rich.rs; then
            printf 'MISSING: %s\n' "$selector" >&2
            exit 1
        fi
    done
    printf '%s' "$contract_selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! rg -F -q "fn $selector(" crates/channels/tests/rich_adapter_contract.rs; then
            printf 'MISSING: %s\n' "$selector" >&2
            exit 1
        fi
    done
}

run_selectors() {
    printf '%s' "$module_selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        cargo test -p botbook-channels "$selector"
    done
    printf '%s' "$contract_selectors" | while IFS= read -r selector; do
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
        printf '%s\n' 'PASS: all six Discord serializer and five cross-adapter selectors are present; Cargo was not invoked.'
        ;;
    --run)
        check_selectors
        run_selectors
        printf '%s\n' 'PASS: pure Discord serializer conformance selectors passed; Discord ingress, dispatch and delivery remain NOT DONE / COULD NOT TEST.'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
