#!/bin/sh
set -eu
umask 077
case "${DATA_DIR:-/data}" in /*) ;; *) printf '%s\n' 'invalid_data_dir' >&2; exit 1;; esac
for value in "${PUID:-1000}" "${PGID:-1000}"; do
    case "$value" in ''|*[!0-9]*) printf '%s\n' 'invalid_identity' >&2; exit 1;; esac
    if [ "${#value}" -gt 5 ] || [ "$value" -lt 1 ] || [ "$value" -gt 60000 ]; then
        printf '%s\n' 'invalid_identity' >&2
        exit 1
    fi
done
mkdir -p "$DATA_DIR"
if [ "$(id -u)" = 0 ]; then
    chown -R "$PUID:$PGID" "$DATA_DIR"
    exec setpriv --reuid="$PUID" --regid="$PGID" --clear-groups --no-new-privs "$@"
fi
exec "$@"
