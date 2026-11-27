#!/bin/sh
set -eu

usage() {
    cat <<'HELP'
Usage: scripts/gate-f4-context-compaction-design.sh [--help|--check-only]

Audit the current session-context boundary against the F4 compaction design packet.
This is a no-Cargo design preflight, not an implementation gate. Until implementation
selectors exist, default mode reports NOT DONE and exits 1.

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

root=${CONTEXT_COMPACTION_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require() {
    file=$1
    needle=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "$needle" "$root/$file"; then
        printf 'FAIL: expected source/design marker missing: %s :: %s\n' "$file" "$needle" >&2
        exit 1
    fi
}

require crates/core/src/lib.rs 'pub struct SessionContext'
require crates/core/src/lib.rs 'pub enum ContextTrust'
require crates/store/src/sessions.rs 'fn bound_context('
require crates/store/src/sessions.rs 'pub fn update_summary('
require crates/store/src/sessions.rs 'pub(super) fn capture('
require crates/store/migrations/006-sessions.sql 'context_snapshot'
require crates/api/src/sessions.rs '/sessions/{session}/summary'
require docs/spikes/f4-context-compaction-contract.md '## What remains undefined'
require docs/spikes/f4-context-compaction-contract.md '## Future selector names'
require docs/spikes/f4-context-compaction-contract.md 'No migration is proposed.'

for selector in \
    context_compaction_is_bounded_revisioned_audited_and_preserves_raw_history \
    context_compaction_replay_and_stale_revision_do_not_overwrite_newer_summary \
    compaction_after_claim_does_not_rewrite_frozen_task_context \
    context_compaction_is_authenticated_bounded_and_org_scoped \
    compacted_context_remains_untrusted_and_has_no_authority_effects
do
    if grep -R -Fq "fn $selector" "$root/crates"; then
        printf 'FAIL: design-only gate is stale; implementation selector exists: %s\n' "$selector" >&2
        exit 1
    fi
done

printf '%s\n' 'PASS: bounded session context, manual revisioned summaries, freeze boundary, and unresolved compaction policy are documented.'
printf '%s\n' 'NOT DONE: automatic context compaction has no implementation selectors; see docs/spikes/f4-context-compaction-contract.md and Q19.'
if [ "${1:-}" = "--check-only" ]; then
    printf '%s\n' 'PASS: check-only completed without Cargo.'
    exit 0
fi
exit 1
