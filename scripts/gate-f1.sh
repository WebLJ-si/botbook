#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sh scripts/check-core.sh
printf '%s\n' 'F1 NOT DONE: mock core checks passed, but CLI drivers, sandbox integration, channel reference, full sessions/mechanical operations and complete container gate are not implemented/verified. See docs/PROGRESS.md.'
exit 1
