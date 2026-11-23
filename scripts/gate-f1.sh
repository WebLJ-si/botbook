#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sh scripts/check-core.sh
printf '%s\n' 'F1 NOT DONE: core/wizard/channel fixture checks passed, but real Claude/Codex transport and a proven per-agent sandbox remain unavailable. Real CLI integration cannot pass; see docs/PROGRESS.md and docs/QUESTIONS.md.'
exit 1
