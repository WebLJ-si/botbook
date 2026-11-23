#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sh scripts/check-core.sh
printf '%s\n' 'F1 NOT DONE: CLI execution/onboarding and sandbox helper are implemented, but supported-host enforcement and actual isolated provider response remain unverified here. See docs/PROGRESS.md and run scripts/smoke-isolated-clis.py --require-enforcement on the deployment host.'
exit 1
