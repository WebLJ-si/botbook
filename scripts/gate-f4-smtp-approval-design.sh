#!/bin/sh
set -eu
case "${1:-}" in
    --help|-h) printf '%s\n' 'Usage: scripts/gate-f4-smtp-approval-design.sh [--help|--check-only]' 'Source-maps the unresolved Q25 SMTP approval contract; no Cargo or network.'; exit 0 ;;
    --check-only|'') ;;
    *) printf '%s\n' 'Unknown option.' >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || exit 2
root=${SMTP_APPROVAL_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require() {
    file=$1 marker=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "$marker" "$root/$file"; then
        printf 'FAIL: expected source/design marker missing: %s :: %s\n' "$file" "$marker" >&2
        exit 1
    fi
}
require docs/implementation-guide.md 'Email is a built-in IMAP/SMTP application: read-only by default, sending needs approval'
require docs/ui-build-guide.md 'IMAP/SMTP application | Not implemented'
require docs/spikes/f4-smtp-approval-contract.md '## Q25 owner decisions'
require docs/QUESTIONS.md 'Q25 (2026-11-27)'
require docs/PROGRESS.md 'SMTP sending remains NOT DONE pending Q25'
printf '%s\n' 'PASS: SMTP send absence and approval-policy boundary are source-mapped.'
printf '%s\n' 'NOT DONE: SMTP sending remains unresolved pending Q25.'
if [ "${1:-}" = '--check-only' ]; then
    printf '%s\n' 'PASS: check-only completed without Cargo or network.'
    exit 0
fi
exit 1
