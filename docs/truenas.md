# Docker / TrueNAS development notes — NOT VERIFIED

Docker client is installed on the development Mac, but its daemon is unavailable. `docker compose config --quiet` passed (static validation only). No image, entrypoint, Compose boot, PUID/PGID mapping, healthcheck, sandbox or TrueNAS install has been executed here. These files are provisional development examples, not a deployment recommendation.

One image builds the Rust daemon and serverctl on Debian. It does not bundle functional Claude/Codex runners yet. `/data` is the only application state mount. PUID/PGID default to 1000/1000; numeric non-root values 1–60000 are accepted. The root entrypoint adjusts ownership under DATA_DIR then drops identity with setpriv/no-new-privileges. Review ownership changes before pointing it at an existing dataset.

Provisional Linux commands (not run):

```sh
docker compose build
docker compose run --rm botbook serverctl init 'My organization' owner
docker compose up -d
docker compose exec botbook serverctl verify-audit
```

The example uses Linux host networking because the development daemon intentionally rejects non-loopback listeners. The service is reachable only from the host, not directly over the LAN. A remote access/TLS design is still pending. For TrueNAS Custom Apps, use a dedicated dataset mounted at /data, matching dataset owner IDs, and evaluate host-network implications before installation. No TrueNAS manifest has been validated.

The base image never mounts docker.sock and starts no sibling containers. HOST_DATA_DIR mapping, GPU passthrough and Linux sandbox experiments are pending; no broad capabilities, privileged mode or seccomp relaxation has been added.

The image healthcheck verifies that the unauthenticated health route rejects with 401; it is liveness only, not an authenticated database-readiness check. An authorized health read requires a bearer token and X-Organization-ID header.
