#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: sh scripts/gate-f5-rich-blocks.sh [--check-selectors|--run]

  --check-selectors  Verify the rich-block test selectors without running Cargo.
  --run              Run the focused rich-block and migration tests.
  --help             Show this help.
EOF
}

check_selectors() {
    checks='
crates/core/src/rich_blocks.rs|fn rich_blocks_accept_bounded_typed_chart_image_and_registered_components
crates/core/src/rich_blocks.rs|fn rich_blocks_reject_unknown_fields_and_code_or_url_fields
crates/core/src/rich_blocks.rs|fn rich_blocks_enforce_block_count_shape_and_payload_bounds
crates/core/src/rich_blocks.rs|fn text_channels_receive_fallback_and_web_receives_structured_blocks
crates/store/src/collaboration.rs|fn rich_message_blocks_persist_and_participate_in_idempotency
crates/api/src/collaboration.rs|async fn rich_message_blocks_are_authenticated_bounded_and_round_trip
crates/api/src/collaboration.rs|fn rich_message_block_schema_is_in_generated_openapi
crates/store/src/routes.rs|fn migration_22_to_40_restores_route_indexes_f3_tables_and_rich_blocks
crates/store/src/lib.rs|fn opening_sibling_migration_40_without_rich_block_marker_fails_closed
'
    printf '%s' "$checks" | while IFS='|' read -r path selector; do
        [ -n "$path" ] || continue
        if ! rg -F -q "$selector" "$path"; then
            printf 'FAIL: missing rich-block selector: %s in %s\n' "$selector" "$path" >&2
            exit 1
        fi
    done
}

case "${1:---run}" in
    --help|-h)
        usage
        ;;
    --check-selectors)
        check_selectors
        printf 'PASS: rich-block selectors present; Cargo was not invoked\n'
        ;;
    --run)
        check_selectors
        cargo test -p botbook-core rich_blocks::tests
        cargo test -p botbook-store rich_message_blocks_persist_and_participate_in_idempotency
        cargo test -p botbook-api rich_message_blocks_are_authenticated_bounded_and_round_trip
        cargo test -p botbook-api rich_message_block_schema_is_in_generated_openapi
        cargo test -p botbook-store migration_22_to_40_restores_route_indexes_f3_tables_and_rich_blocks
        cargo test -p botbook-store opening_sibling_migration_40_without_rich_block_marker_fails_closed
        printf 'PASS: rich-block contract slice; channel delivery/UI integration remains a separate F5 requirement\n'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
