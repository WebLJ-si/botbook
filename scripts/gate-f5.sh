#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: sh scripts/gate-f5.sh [--check-only|--run]

  --check-only  Preflight only the F5 focused gates present on this branch.
                Never invokes Cargo.
  --run         Run present F5 focused gates and check-core, then report the
                remaining implementation-guide F5 acceptance gaps.
EOF
}

preflight() {
    for path in \
        scripts/check-core.sh \
        scripts/gate-f5-rich-blocks.sh \
        scripts/gate-f5-slack-rich-blocks.sh \
        scripts/gate-f5-discord-rich-blocks.sh \
        scripts/gate-f5-telegram-rich-blocks.sh; do
        if [ ! -f "$path" ]; then
            printf 'FAIL: required local gate is missing: %s\n' "$path" >&2
            return 1
        fi
    done

    # Delegate selector inventories to the focused gates that own them. This
    # deliberately does not discover or assume sibling worktree features.
    sh scripts/gate-f5-rich-blocks.sh --check-selectors
    sh scripts/gate-f5-slack-rich-blocks.sh --check-only
    sh scripts/gate-f5-discord-rich-blocks.sh --check-only
    sh scripts/gate-f5-telegram-rich-blocks.sh --check-only
}

report_remaining_scope() {
    cat <<'EOF'
F5 acceptance status for this branch:
  PARTIAL: rich-block schema, persistence and channel payload formatters; the
           client renderer and persisted-message channel delivery are absent.
  PARTIAL: pure Slack rich-block serializer; signed channel ingress, outbound
           delivery and an extension smoke are absent.
  PARTIAL: pure Discord rich-block serializer and shared Slack/Discord contract
           tests; signed ingress, task dispatch, outbound delivery and an
           extension smoke are absent.
  PARTIAL: pure Telegram rich-block fallback formatter; delivery of persisted
           rich messages and an extension smoke are absent.
  NOT DONE: browser/computer runtime and scoped action policy (Q15 unresolved).
  NOT DONE: remote desktop transport, active-session lifecycle and revocation.
  NOT DONE: Discord signed ingress, task dispatch, outbound delivery and
            extension smoke.
  NOT DONE: mutually authenticated remote-node agent and file-transfer smoke.
  NOT DONE: dashboard-agent runtime (Q16 unresolved).
  NOT DONE: Composio runtime and consent/credential boundary (Q17 unresolved).

F5 phase gate remains NOT DONE: this branch contains only the local rich-block,
Slack serializer, Discord serializer and Telegram formatter focused gates.
This matrix is branch-local and does not attribute results from sibling branches.
EOF
}

case "${1:---run}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-only)
        preflight
        printf '%s\n' 'PASS: present F5 focused-gate selectors; Cargo was not invoked.'
        ;;
    --run)
        preflight
        sh scripts/gate-f5-rich-blocks.sh --run
        sh scripts/gate-f5-slack-rich-blocks.sh --run
        sh scripts/gate-f5-discord-rich-blocks.sh --run
        sh scripts/gate-f5-telegram-rich-blocks.sh --run
        sh scripts/check-core.sh
        report_remaining_scope
        exit 1
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
