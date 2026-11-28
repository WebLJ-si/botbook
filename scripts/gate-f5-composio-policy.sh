#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5-composio-policy.sh [--check-only|--run]

Focused gate for the non-executable Composio policy contract. This is not the
full F5 gate. --check-only validates test selectors without invoking Cargo.
--run executes the selected core tests; mandatory workspace checks remain
separate.
EOF
}

case "${1:---run}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-only)
        for selector in \
            composio_policy_defaults_to_deny_without_consent \
            composio_policy_requires_current_admin_consent_revision_and_action \
            composio_policy_revalidates_live_task_scope_state_and_expiry \
            composio_policy_arguments_are_fixed_bounded_and_reject_unknown_fields \
            composio_policy_audit_contains_identifiers_only
        do
            if ! grep -Eq "fn ${selector}\\(" crates/core/src/composio.rs; then
                printf 'MISSING: %s\n' "$selector" >&2
                exit 1
            fi
        done
        printf '%s\n' 'PASS: all five Composio policy selectors are present; Cargo was not invoked.'
        ;;
    --run)
        cargo test -p botbook-core composio_policy
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
