#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

usage() {
    cat <<'EOF'
Usage: sh scripts/gate-f5.sh [--check-only|--check-selectors|--run]

  --check-only       Preflight all composed F5 focused gates present on this
                     branch. Never invokes Cargo.
  --check-selectors  Alias for --check-only.
  --run              Run all composed F5 focused gates and check-core, then
                     report the remaining implementation-guide F5 runtime gaps.
EOF
}

preflight() {
    for path in \
        scripts/check-core.sh \
        scripts/check-f5-node-migration-lineage.py \
        scripts/gate-f5-rich-blocks.sh \
        scripts/gate-f5-slack-rich-blocks.sh \
        scripts/gate-f5-discord-rich-blocks.sh \
        scripts/gate-f5-telegram-rich-blocks.sh \
        scripts/gate-f5-discord-interactions.sh \
        scripts/gate-f5-remote-desktop.sh \
        scripts/gate-f5-node-certificates.sh \
        scripts/gate-f5-node-mtls-transfer.sh \
        scripts/gate-f5-mtls-artifact-handoff.sh \
        scripts/gate-f5-composio-policy.sh; do
        if [ ! -f "$path" ]; then
            printf 'FAIL: required local gate is missing: %s\n' "$path" >&2
            return 1
        fi
    done

    sh scripts/gate-f5-rich-blocks.sh --check-selectors
    sh scripts/gate-f5-slack-rich-blocks.sh --check-only
    sh scripts/gate-f5-discord-rich-blocks.sh --check-only
    sh scripts/gate-f5-telegram-rich-blocks.sh --check-only
    sh scripts/gate-f5-discord-interactions.sh --check-only
    sh scripts/gate-f5-remote-desktop.sh --check-selectors
    sh scripts/gate-f5-node-certificates.sh --check-selectors
    sh scripts/gate-f5-node-mtls-transfer.sh --check-only
    sh scripts/gate-f5-mtls-artifact-handoff.sh --check-only
    sh scripts/gate-f5-composio-policy.sh --check-only
}

report_remaining_scope() {
    cat <<'EOF'
F5 acceptance status for the unified checkout (schema57, F5 migrations051-054):
  PARTIAL: rich-block schema (051), persistence and pure Slack/Discord/Telegram
           payload formatters; persisted-message outbound channel delivery
           and end-to-end client rich-block rendering remain unverified.
  PARTIAL: Discord Ed25519 PING ingress and bounded guild chat-input command
           candidate decoding (returns 501); Q12 guild allowlist/binding,
           replay ledger, task dispatch and outbound delivery remain NOT DONE.
  PARTIAL: task-bound view-first remote desktop lease and separate input grant
           metadata (052); live RDP/VNC stream transport, visible active-session
           indicator and active closure on expiry/revocation remain NOT DONE.
  PARTIAL: approved node certificate SHA-256 leaf pins (053), loopback mTLS
           transfer proof and task-scoped remote artifact handoff (054); Q14
           daemon mTLS listener wiring, key provisioning and supported-host
           deployment remain NOT DONE / COULD NOT TEST.
  PARTIAL: non-executable fail-closed Composio action policy contract; disabled
           for personal-use v1 per owner Q17 decision (no adapter or secrets).
  NOT DONE: browser/computer runtime and scoped action policy (Q15: read/view-
            first and disabled by default pending sandboxed browser runtime).
  NOT DONE: dashboard-agent runtime (Q16 unresolved).
  NOT DONE: per-extension end-to-end runtime smokes across live transports.

F5 phase gate exits 1 intentionally: focused unit/API/store/loopback proofs and
check-core passed, while the unimplemented runtime transports listed above remain
NOT DONE / COULD NOT TEST.
EOF
}

case "${1:---run}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-only|--check-selectors)
        preflight
        printf '%s\n' 'PASS: all composed F5 focused-gate selectors passed; Cargo was not invoked.'
        ;;
    --run)
        preflight
        sh scripts/gate-f5-rich-blocks.sh --run
        sh scripts/gate-f5-slack-rich-blocks.sh --run
        sh scripts/gate-f5-discord-rich-blocks.sh --run
        sh scripts/gate-f5-telegram-rich-blocks.sh --run
        sh scripts/gate-f5-discord-interactions.sh --run
        sh scripts/gate-f5-remote-desktop.sh --run
        sh scripts/gate-f5-node-certificates.sh
        sh scripts/gate-f5-node-mtls-transfer.sh --run
        sh scripts/gate-f5-mtls-artifact-handoff.sh --run
        sh scripts/gate-f5-composio-policy.sh --run
        sh scripts/check-core.sh
        report_remaining_scope
        exit 1
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
