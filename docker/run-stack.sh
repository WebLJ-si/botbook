#!/bin/bash
# PID 1 supervises both services and joins them before releasing the container lifecycle.
set -eu
umask 077
if [ "$#" -ne 0 ]; then
    printf '%s\n' invalid_input >&2
    exit 1
fi
export BIND_ADDR=127.0.0.1:8080
daemon_pid=
gateway_pid=
stopping=0
stop_children() {
    if [ -n "$daemon_pid" ]; then kill -TERM "$daemon_pid" 2>/dev/null || :; fi
    if [ -n "$gateway_pid" ]; then kill -TERM "$gateway_pid" 2>/dev/null || :; fi
}
on_signal() {
    stopping=1
    stop_children
}
trap on_signal TERM INT HUP
# UI assets are local, trusted deployment files. Reject links which could expose other /data state.
if [ -L "$DATA_DIR/ui" ] || { [ -d "$DATA_DIR/ui" ] && [ -n "$(find "$DATA_DIR/ui" -type l -print -quit)" ]; }; then
    serverctl diagnostic-event gateway_failure || :
    printf '%s\n' invalid_ui_assets >&2
    exit 1
fi
namespace_file=/var/run/secrets/kubernetes.io/serviceaccount/namespace
if [ -r "$namespace_file" ]; then
    BOTBOOK_NAMESPACE="$(cat "$namespace_file")"
    export BOTBOOK_NAMESPACE
fi
if ! caddy validate --config /etc/botbook/Caddyfile --adapter caddyfile >/dev/null 2>&1; then
    serverctl diagnostic-event gateway_failure || :
    exit 1
fi
if [ "$stopping" = 1 ]; then exit 0; fi
botbookd &
daemon_pid=$!
caddy run --config /etc/botbook/Caddyfile --adapter caddyfile >/dev/null 2>&1 &
gateway_pid=$!
if [ "$stopping" = 1 ]; then stop_children; fi
# A signal may interrupt wait; children are never abandoned or given SIGKILL here.
set +e
wait -n "$daemon_pid" "$gateway_pid"
result=$?
trap '' TERM INT HUP
stop_children
wait "$daemon_pid"
daemon_result=$?
wait "$gateway_pid"
gateway_result=$?
set -e
if [ "$stopping" = 1 ]; then
    if [ "$daemon_result" = 0 ] && [ "$gateway_result" = 0 ]; then exit 0; fi
    exit 1
fi
# Either service exiting without a stop request is an unhealthy stack, including an early exit 0.
serverctl diagnostic-event gateway_failure || :
if [ "$result" = 0 ]; then result=1; fi
exit "$result"
