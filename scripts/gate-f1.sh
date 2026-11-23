#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sh scripts/check-core.sh
printf '%s\n' 'F1 NOT DONE: mock core checks passed, but CLI drivers, sandbox integration, channel reference and full CLI/container integration gate are not implemented/verified. See docs/PROGRESS.md.'
exit 1
