#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-slack-rich-blocks.sh [--check-only|--run]

Focused static/selector gate for the pure Slack rich-message serializer. This
does not call Slack and is not the full F5 phase gate.
EOF
}

selectors='
slack_rich_renderer_maps_charts_and_components_to_plain_text_sections
slack_rich_renderer_keeps_image_as_accessible_text_without_url_resolution
slack_rich_renderer_uses_plain_text_for_untrusted_markup_and_mentions
slack_rich_renderer_splits_long_text_on_unicode_boundaries
slack_rich_renderer_rejects_invalid_or_unbounded_domain_values
slack_rich_renderer_rejects_content_over_the_core_contract_limit
slack_rich_renderer_accepts_largest_valid_message_within_slack_bounds
slack_rich_renderer_is_deterministic_and_stays_within_payload_limits
'

check_selectors() {
    printf '%s' "$selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! grep -Fq "fn $selector(" crates/channels/src/slack_rich.rs; then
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
        printf '%s\n' 'PASS: all eight Slack rich-block selectors are present; Cargo was not invoked.'
        ;;
    --run)
        check_selectors
        printf '%s' "$selectors" | while IFS= read -r selector; do
            [ -n "$selector" ] || continue
            cargo test -p botbook-channels "$selector"
        done
        printf '%s\n' 'PASS: pure Slack rich-block serializer selectors passed; Slack delivery remains NOT DONE / COULD NOT TEST.'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
