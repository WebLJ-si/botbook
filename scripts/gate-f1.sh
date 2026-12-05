#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sh scripts/check-core.sh
docker build -t botbook:dev .
python3 scripts/smoke-docker.py
python3 scripts/smoke-compose.py
python3 scripts/smoke-ui.py
python3 scripts/smoke-desktop-proxy.py
python3 scripts/smoke-collaboration-docker.py
python3 scripts/smoke-organization-compose.py
python3 scripts/smoke-endpoints-docker.py
python3 scripts/smoke-diagnostics-docker.py
printf '%s\n' 'PASS: F1 core/container acceptance with the mock driver, including setup, bound-agent SSE, restart, backup, audit and role boundaries.'
printf '%s\n' 'COULD NOT TEST: actual isolated provider-account login/model response without an independent account and a supported destination host. Run scripts/smoke-isolated-clis.py --require-enforcement on that host; native Linux CI verifies empty-profile isolation and pinned CLI startup separately.'
