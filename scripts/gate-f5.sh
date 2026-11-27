#!/bin/sh
set -eu

ROOT=${BOTBOOK_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

usage() {
    cat <<'EOF'
Usage: scripts/gate-f5.sh [--help|--check-selectors]

With no option, runs focused remote-desktop authorization tests and the
mandatory workspace/process checks. It then exits 1 while F5 acceptance gaps
remain. --check-selectors is a Cargo-free source preflight, not a test run.
The remote-desktop selectors cover approval metadata only; they do not prove
node identity, a desktop transport, active-session closure, or F5 completion.
EOF
}

check_selectors() {
    [ -d "$ROOT" ] || { echo "missing repository root: $ROOT" >&2; return 1; }
    BOTBOOK_ROOT="$ROOT" sh "$ROOT/scripts/gate-f5-remote-desktop.sh" --check-selectors
}

case "${1:-}" in
    --help|-h)
        usage
        exit 0
        ;;
    --check-selectors)
        check_selectors
        echo "F5 selector preflight passed; Cargo and tests were not run."
        exit 0
        ;;
    '')
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac

check_selectors
cd "$ROOT"
sh scripts/gate-f5-remote-desktop.sh --run
sh scripts/check-core.sh

printf '%s\n' 'PARTIAL: remote-desktop authorization metadata has focused tests; it does not authenticate nodes or start/close a desktop transport.'
printf '%s\n' 'COULD NOT TEST: mutually authenticated node enrollment/connection and supported-node integration.'
printf '%s\n' 'NOT DONE: visible active-session tracking, transport-enforced input denial, and expiry/revocation closing an active session.'
printf '%s\n' 'NOT DONE: full F5 phase acceptance; this gate intentionally exits nonzero until every required module and native smoke passes.'
exit 1
