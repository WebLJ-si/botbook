#!/bin/sh
set -eu
cd "$(dirname "$0")"
docker build -t botbook-sandbox-spike .
result=0
printf '%s\n' 'Landlock under default seccomp and no extra capabilities:'
if docker run --rm --network none botbook-sandbox-spike; then
    printf '%s\n' 'LANDLOCK_BASELINE_PASSED'
else
    printf '%s\n' 'LANDLOCK_BASELINE_FAILED';result=1
fi
printf '%s\n' 'Bubblewrap user/PID/network namespaces under the same default policy:'
if docker run --rm --network none botbook-sandbox-spike bwrap --unshare-user --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev -- /bin/true; then
    printf '%s\n' 'BUBBLEWRAP_BASELINE_PASSED'
else
    printf '%s\n' 'BUBBLEWRAP_BASELINE_FAILED';result=1
fi
if [ "${1:-}" = --diagnose-unconfined ]; then
    printf '%s\n' 'DIAGNOSTIC ONLY: seccomp disabled, non-root/no network/no host mounts; never a production setting'
    if ! docker run --rm --network none --security-opt seccomp=unconfined botbook-sandbox-spike; then
        printf '%s\n' 'LANDLOCK_UNCONFINED_FAILED'
    fi
    if ! docker run --rm --network none --security-opt seccomp=unconfined botbook-sandbox-spike bwrap --unshare-user --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev -- /bin/true; then
        printf '%s\n' 'BUBBLEWRAP_UNCONFINED_FAILED'
    fi
fi
exit "$result"
