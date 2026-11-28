#!/bin/sh
set -eu
case "${1:-}" in
    --help|-h) printf '%s\n' 'Usage: scripts/gate-f4-mechanical-trigger-design.sh [--help|--check-only]' 'Source-maps the unresolved Q24 mechanical-trigger contract; no Cargo or runtime changes.'; exit 0 ;;
    --check-only|'') ;;
    *) printf '%s\n' 'Unknown option.' >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || exit 2
root=${MECHANICAL_TRIGGER_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require() {
    file=$1 marker=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "$marker" "$root/$file"; then
        printf 'FAIL: expected source/design marker missing: %s :: %s\n' "$file" "$marker" >&2
        exit 1
    fi
}
require docs/implementation-guide.md 'library of mechanical operations with triggers'
require crates/core/src/lib.rs 'pub enum MechanicalOperation'
require crates/drivers/src/mechanical.rs 'pub fn run(operation: &MechanicalOperation, input: &str)'
require docs/spikes/f4-mechanical-trigger-contract.md '## Q24 owner decisions'
require docs/QUESTIONS.md 'Q24 (2026-11-27)'
require docs/PROGRESS.md 'Triggerable mechanical operations remain NOT DONE pending Q24'
printf '%s\n' 'PASS: existing fixed mechanical operations and missing trigger policy are source-mapped.'
printf '%s\n' 'NOT DONE: triggerable mechanical operations remain unresolved pending Q24.'
if [ "${1:-}" = '--check-only' ]; then
    printf '%s\n' 'PASS: check-only completed without Cargo.'
    exit 0
fi
exit 1
