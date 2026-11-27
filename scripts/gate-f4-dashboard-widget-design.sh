#!/bin/sh
set -eu

usage() {
    cat <<'HELP'
Usage: scripts/gate-f4-dashboard-widget-design.sh [--help|--check-only]

Check the source-grounded F4 dashboard-widget contract gap. This is a no-Cargo
design preflight; it deliberately keeps widget schemas/templates NOT DONE until
owner decision Q22 is answered.

Options:
  --help        Show this help.
  --check-only  Validate source, matrix and unresolved-decision markers.
HELP
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) ;;
    "") ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }
root=${DASHBOARD_WIDGET_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require() {
    file=$1 marker=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "$marker" "$root/$file"; then
        printf 'FAIL: expected source/contract marker missing: %s :: %s\n' "$file" "$marker" >&2
        exit 1
    fi
}
require docs/implementation-guide.md 'dashboard specification, widget library and templates with SSE-driven refresh (zero tokens)'
require docs/ui-build-guide.md 'Observed backend/runtime state, visible tasks, available agent/profile metadata'
require crates/store/src/task_list.rs 'actor.read(true)?;'
require crates/store/src/results.rs 'actor.admin()?;'
require crates/store/src/budgets.rs 'actor.admin()?;'
require docs/QUESTIONS.md 'Q22'
require docs/spikes/f4-dashboard-widget-contract.md '## Acceptance matrix'
require docs/spikes/f4-dashboard-widget-contract.md 'Never widen these reads to members/readers.'
require docs/spikes/f4-dashboard-widget-contract.md 'zero tokens'
require docs/spikes/f4-dashboard-widget-contract.md '## Q22 decision needed'

printf '%s\n' 'PASS: dashboard data-source roles and missing widget/template decisions are source-mapped.'
printf '%s\n' 'NOT DONE: widget catalog and templates remain unspecified pending owner decision Q22.'
if [ "${1-}" = "--check-only" ]; then
    printf '%s\n' 'PASS: check-only completed without Cargo.'
    exit 0
fi
exit 1
