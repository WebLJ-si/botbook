#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-discord-interactions.sh [--check-only|--run]

Focused gate (12 selectors) for default-off Discord PING and bounded command candidate ingress.
This is not the full F5 gate and does not contact Discord. --check-only checks
test selectors without invoking Cargo.
EOF
}

selectors='
application_key_parser_requires_fixed_hex_public_key
valid_signed_ping_returns_pong_without_persistent_side_effects
command_candidate_decoder_returns_typed_bounded_values
valid_signed_command_returns_candidate_without_persistent_side_effects
signed_malformed_command_shapes_fail_without_store_writes
signed_duplicate_json_keys_fail_without_store_writes
default_disabled_route_does_not_read_body_or_touch_store
invalid_signature_and_malformed_headers_fail_before_json_parse_without_store_writes
stale_or_duplicate_signature_headers_fail_without_store_writes
oversized_body_is_rejected_without_store_writes
oversized_declared_length_is_rejected_before_body_read
signed_non_ping_and_malformed_json_fail_without_store_writes
'

check_selectors() {
    printf '%s' "$selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! grep -F -q "fn $selector(" crates/api/src/discord_interactions.rs; then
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
        printf '%s\n' 'PASS: all twelve Discord interaction selectors are present; Cargo was not invoked.'
        ;;
    --run)
        check_selectors
        printf '%s' "$selectors" | while IFS= read -r selector; do
            [ -n "$selector" ] || continue
            cargo test -p botbook-api "$selector"
        done
        printf '%s\n' 'PASS: Discord ingress selectors passed; command handling and task dispatch remain NOT DONE / COULD NOT TEST.'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
