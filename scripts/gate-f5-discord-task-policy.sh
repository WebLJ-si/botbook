#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-discord-task-policy.sh [--check-only|--run]

Focused F5 gate for the pure Discord task-dispatch policy contract. This is
not the full F5 gate and does not parse requests, persist bindings, create
tasks, or contact Discord. --check-only verifies Rust test selectors without
invoking Cargo.
EOF
}

selectors='
snowflakes_require_canonical_nonzero_bounded_decimal
default_policy_denies_even_a_valid_guild_member
configured_binding_authorizes_only_exact_app_guild_channel_and_member
direct_messages_wrong_app_guild_and_channel_fail_closed
non_allowlisted_member_is_denied_without_role_or_identity_mapping
duplicate_channel_binding_member_and_guild_org_conflict_are_rejected
channel_and_allowlist_cardinality_are_bounded
'

check_selectors() {
    printf '%s' "$selectors" | while IFS= read -r selector; do
        [ -n "$selector" ] || continue
        if ! rg -F -q "fn $selector(" crates/core/src/discord_policy.rs; then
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
        printf '%s\n' 'PASS: all seven Discord policy selectors are present; Cargo was not invoked.'
        ;;
    --run)
        check_selectors
        printf '%s' "$selectors" | while IFS= read -r selector; do
            [ -n "$selector" ] || continue
            cargo test -p botbook-core "$selector"
        done
        printf '%s\n' 'PASS: pure Discord task policy selectors passed; endpoint dispatch remains NOT DONE / COULD NOT TEST.'
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
