#!/bin/sh
set -eu

usage() {
    cat <<'HELP'
Usage: scripts/gate-f4-backup-retention-design.sh [--help|--check-only]

Audit the source-grounded F4 backup, retention, and erasure policy packet.
This is a no-Cargo design preflight. No destructive policy or implementation is
selected; default mode reports NOT DONE and exits 1.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify source and unresolved-policy markers without Cargo.
HELP
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) ;;
    "") ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

root=${BACKUP_RETENTION_GATE_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}
require() {
    file=$1
    marker=$2
    if [ ! -f "$root/$file" ] || ! grep -Fq "$marker" "$root/$file"; then
        printf 'FAIL: expected source/design marker missing: %s :: %s\n' "$file" "$marker" >&2
        exit 1
    fi
}

require crates/daemon/src/serverctl.rs '"backup"'
require crates/store/src/lib.rs 'pub fn backup(&self, destination: &Path)'
require crates/store/src/lib.rs 'pub fn verify_audit(&self)'
require crates/store/migrations/031-agent-bus.sql 'agent_bus_request_immutable_delete'
require docs/api.md 'serverctl backup'
require docs/spikes/f4-backup-retention-contract.md '## Owner and legal-policy choices before implementation'
require docs/spikes/f4-backup-retention-contract.md '## Minimum future acceptance'
require docs/spikes/f4-backup-retention-contract.md 'No schema migration, pruning implementation, backup deletion, database read, key operation, or restore was performed.'
require docs/QUESTIONS.md 'Q21 (2026-11-27)'
require docs/PROGRESS.md 'Full-server backup and retention remain NOT DONE'

printf '%s\n' 'PASS: current single-database backup, audit-chain boundary, and immutable provenance are source-mapped.'
printf '%s\n' 'NOT DONE: full-server backup, retention, restore, and erasure remain unresolved pending policy Q21.'
if [ "${1-}" = '--check-only' ]; then
    printf '%s\n' 'PASS: check-only completed without Cargo or destructive operations.'
    exit 0
fi
exit 1
