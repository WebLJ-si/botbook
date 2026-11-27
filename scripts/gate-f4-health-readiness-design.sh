#!/bin/sh
set -eu

usage() {
    cat <<'HELP'
Usage: scripts/gate-f4-health-readiness-design.sh [--help|--check-only]

Audit the current liveness/authenticated-health boundary and its pending F4 policy.
This is a no-Cargo design preflight, not a runtime health gate. Until the readiness
scope is selected and implementation tests exist, default mode reports NOT DONE.

Options:
  --help        Show this help.
  --check-only  Verify source and design markers without invoking Cargo.
HELP
}

case "${1:-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) ;;
    "") ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

root=${HEALTH_READINESS_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require() {
    file=$1
    needle=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "$needle" "$root/$file"; then
        printf 'FAIL: expected source/design marker missing: %s :: %s\n' "$file" "$needle" >&2
        exit 1
    fi
}

require Dockerfile "write-out '%{http_code}' http://127.0.0.1:8090/health)\" = 401"
require crates/api/src/lib.rs 'async fn health('
require crates/api/src/lib.rs 'db(state.store, org, token, |_, actor| actor.read(false)).await?'
require crates/api/src/lib.rs '"production_ready":false'
require docs/spikes/f4-health-readiness-contract.md '## Decisions required before implementation'
require docs/spikes/f4-health-readiness-contract.md '## Future acceptance tests'
require docs/QUESTIONS.md 'Q20 (2026-11-27)'
require docs/PROGRESS.md 'health/readiness implementation remains NOT DONE'

for selector in \
    health_liveness_is_constant_and_tenant_independent \
    health_readiness_is_org_scoped_bounded_and_redacted \
    health_readiness_tracks_only_required_worker_lifecycle
do
    if grep -R -Fq "fn $selector" "$root/crates"; then
        printf 'FAIL: design-only gate is stale; implementation selector exists: %s\n' "$selector" >&2
        exit 1
    fi
done

printf '%s\n' 'PASS: Docker liveness and authenticated per-organization health boundary documented.'
printf '%s\n' 'NOT DONE: readiness scope/lifecycle/authorization policy is unresolved; see health-readiness packet and Q20.'
if [ "${1:-}" = "--check-only" ]; then
    printf '%s\n' 'PASS: check-only completed without Cargo.'
    exit 0
fi
exit 1
