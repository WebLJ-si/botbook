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
export HOME="$DATA_DIR/home"
export XDG_DATA_HOME="$DATA_DIR/caddy/data"
export XDG_CONFIG_HOME="$DATA_DIR/caddy/config"
export XDG_CACHE_HOME="$DATA_DIR/cache"
export XDG_STATE_HOME="$DATA_DIR/state"
export NPM_CONFIG_CACHE="$DATA_DIR/cache/npm"
export TMPDIR="$DATA_DIR/tmp"
mkdir -p "$DATA_DIR"
mkdir -p "$DATA_DIR/home" "$DATA_DIR/tmp" "$DATA_DIR/cache" "$DATA_DIR/cache/npm" \
    "$DATA_DIR/state" "$DATA_DIR/caddy" "$DATA_DIR/models/ollama" \
    "$DATA_DIR/desktops/botbook-desktop-main" "$DATA_DIR/backups"
if [ "${1:-}" = serve ]; then
    shift
    set -- /usr/local/bin/run-stack "$@"
fi
if [ "$(id -u)" = 0 ]; then
    chown -R "$PUID:$PGID" "$DATA_DIR"
    if [ "${BOTBOOK_DESKTOP_RUNNER_ENABLED:-0}" = "1" ] && [ -S /var/run/docker.sock ]; then
        DOCKER_GID="$(stat -c '%g' /var/run/docker.sock 2>/dev/null || true)"
        case "$DOCKER_GID" in
            ''|*[!0-9]*) ;;
            *) exec setpriv --reuid="$PUID" --regid="$PGID" --groups="$PGID,$DOCKER_GID" --no-new-privs "$@" ;;
        esac
    fi
    exec setpriv --reuid="$PUID" --regid="$PGID" --clear-groups --no-new-privs "$@"
fi
exec "$@"
