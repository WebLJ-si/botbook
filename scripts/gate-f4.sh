#!/bin/sh
set -eu

usage() {
    cat <<'HELP'
Usage: scripts/gate-f4.sh [--help | --check-only]

Compose the currently available F4 focused gates, including bounded script CLI,
versioned agent skills, approval-gated schedules, signed webhook task flow,
content-free lifecycle logs, and OpenAI endpoint bounds, then run workspace verification.
This is an intentionally incomplete phase gate: unresolved F4 requirements are
reported as NOT DONE and the full run exits 1 after successful verification.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Validate all component selectors and status markers without Cargo.

Full run requires at least 5 GiB free before starting Cargo.
HELP
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) check_only=1 ;;
    "") check_only=0 ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

root=${F4_GATE_REPO_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
run_preflights() {
    CONTEXT_COMPACTION_GATE_ROOT="$root" sh "$root/scripts/gate-f4-context-compaction-design.sh" --check-only || return 1
    HEALTH_READINESS_GATE_ROOT="$root" sh "$root/scripts/gate-f4-health-readiness-design.sh" --check-only || return 1
    BACKUP_RETENTION_GATE_ROOT="$root" sh "$root/scripts/gate-f4-backup-retention-design.sh" --check-only || return 1
    DASHBOARD_WIDGET_GATE_ROOT="$root" sh "$root/scripts/gate-f4-dashboard-widget-design.sh" --check-only || return 1
    MECHANICAL_TRIGGER_GATE_ROOT="$root" sh "$root/scripts/gate-f4-mechanical-trigger-design.sh" --check-only || return 1
    SMTP_APPROVAL_GATE_ROOT="$root" sh "$root/scripts/gate-f4-smtp-approval-design.sh" --check-only || return 1
    STRUCTURED_LOG_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-structured-logs.sh" --check-only || return 1
    DASHBOARD_REFRESH_GATE_ROOT="$root" sh "$root/scripts/gate-f4-dashboard-refresh.sh" --check-only || return 1
    INEFFICIENCY_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-inefficiency.sh" --check-only || return 1
    MAILBOX_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-mailbox.sh" --check-only || return 1
    OBSERVABILITY_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-observability.sh" --check-only || return 1
    (cd "$root" && sh scripts/gate-f4-script-cli.sh --check-selectors) || return 1
    (cd "$root" && sh scripts/gate-f4-agent-skills.sh --check-selectors) || return 1
    BOTBOOK_ROOT="$root" sh "$root/scripts/gate-f4-schedules.sh" --check-selectors || return 1
    BOTBOOK_ROOT="$root" sh "$root/scripts/gate-f4-webhook.sh" --check-selectors || return 1
    F4_AGENT_LOOPS_ROOT="$root" sh "$root/scripts/gate-f4-agent-loops.sh" --check-selectors || return 1
    (cd "$root" && sh scripts/gate-f4-openai-bounds.sh --check-selectors) || return 1
    grep -Fq '## Gate-to-guide matrix' "$root/docs/spikes/f4-gate-composition.md" || return 1
    grep -Fq 'Full F4 status remains NOT DONE.' "$root/docs/spikes/f4-gate-composition.md" || return 1
    grep -Fq 'scripts/gate-f4.sh' "$root/docs/PROGRESS.md" || return 1
}

if ! run_preflights; then
    printf '%s\n' 'FAIL: F4 selector/status preflight; Cargo was not invoked.' >&2
    exit 1
fi
if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: F4 component selector/status preflight; Cargo was not invoked.'
    printf '%s\n' 'F4 status remains NOT DONE.'
    exit 0
fi

available_kb=$(df -Pk "$root" | awk 'NR == 2 { print $4 }')
case "$available_kb" in *[!0-9]*|'') printf '%s\n' 'FAIL: unable to read free disk space.' >&2; exit 2 ;; esac
if [ "$available_kb" -lt 5242880 ]; then
    printf 'COULD NOT TEST: %s KiB free is below 5242880 KiB; Cargo was not invoked.\n' "$available_kb" >&2
    exit 1
fi

CONTEXT_COMPACTION_GATE_ROOT="$root" sh "$root/scripts/gate-f4-context-compaction-design.sh" --check-only
HEALTH_READINESS_GATE_ROOT="$root" sh "$root/scripts/gate-f4-health-readiness-design.sh" --check-only
BACKUP_RETENTION_GATE_ROOT="$root" sh "$root/scripts/gate-f4-backup-retention-design.sh" --check-only
DASHBOARD_WIDGET_GATE_ROOT="$root" sh "$root/scripts/gate-f4-dashboard-widget-design.sh" --check-only
MECHANICAL_TRIGGER_GATE_ROOT="$root" sh "$root/scripts/gate-f4-mechanical-trigger-design.sh" --check-only
SMTP_APPROVAL_GATE_ROOT="$root" sh "$root/scripts/gate-f4-smtp-approval-design.sh" --check-only
STRUCTURED_LOG_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-structured-logs.sh" --check-only
DASHBOARD_REFRESH_GATE_ROOT="$root" sh "$root/scripts/gate-f4-dashboard-refresh.sh"
INEFFICIENCY_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-inefficiency.sh"
MAILBOX_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-mailbox.sh"
OBSERVABILITY_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-observability.sh"
STRUCTURED_LOG_GATE_REPO_ROOT="$root" sh "$root/scripts/gate-f4-structured-logs.sh"
(cd "$root" && sh scripts/gate-f4-script-cli.sh --run)
(cd "$root" && sh scripts/gate-f4-agent-skills.sh --run)
BOTBOOK_ROOT="$root" sh "$root/scripts/gate-f4-schedules.sh"
BOTBOOK_ROOT="$root" sh "$root/scripts/gate-f4-webhook.sh"
F4_AGENT_LOOPS_ROOT="$root" sh "$root/scripts/gate-f4-agent-loops.sh" --run
(cd "$root" && sh scripts/gate-f4-openai-bounds.sh --run)
(cd "$root" && sh scripts/check-core.sh)

cat "$root/docs/spikes/f4-gate-composition.md"
printf '%s\n' 'NOT DONE: F4 still has unresolved guide requirements; see the matrix above.' >&2
exit 1
