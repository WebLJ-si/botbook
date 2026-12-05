# Docker and TrueNAS deployment notes

## Verified packaging

The Debian image bundles the Rust daemon/admin CLI, sandbox helper, Node22.23.5, Claude2.1.220, Codex0.146.0 and Caddy2.11.8. The gateway serves compiled public UI assets from DATA_DIR/ui and proxies API/SSE requests to the daemon on container loopback. See [UI integration](ui-integration.md).

Direct Docker, Compose, UI gateway, Docker collaboration and two-organization Compose smokes pass locally on Docker Desktop ARM64 with synthetic identities and mock tasks. They exercise setup/login, UID/GID, read-only root, separate data volumes, authorization, task/SSE flow, audit/backup, restart, supervision and owned-resource cleanup. Exact image identities and CI results are recorded in [progress](PROGRESS.md). They make no provider/model requests.

## Runtime layout

DATA_DIR defaults to /data. It contains organization metadata, per-organization databases, the private application key, provider profiles and public UI files. PUID/PGID default to 1000/1000; accepted numeric values are 1–60000. The root entrypoint adjusts ownership below DATA_DIR, then drops identity with setpriv/no-new-privileges. Match the dedicated dataset's intended owner IDs.

Both Compose manifests use ordinary private bridge networking and publish only the gateway at host loopback port8090. The pull-only `compose.truenas.yaml` differs: it publishes the gateway on every host address so that it can be reached over the LAN. That connection is plain HTTP, so passwords, one-time codes and sign-in tokens are readable on the network. Use it only on a trusted network or behind an HTTPS reverse proxy; `BOTBOOK_BIND` limits the listening address (`127.0.0.1` for a proxy on the same host). The API binds container loopback8080. Host networking, a Docker socket, privileged mode, additional capabilities, GPU mounts and desktop credential directories are not configured.

```sh
docker compose build
docker compose run --rm --no-deps botbook serverctl wizard sl
docker compose up -d
docker compose exec --user 1000:1000 botbook serverctl verify-audit
```

Use the independent [organization deployment manifest](organization-deployment.md) for separate organization machines, named volumes and node labels. Remote access requires an explicitly administered SSH tunnel or HTTPS reverse proxy; the default loopback port is not a public endpoint. Initialization and provider login are independent per organization.

The image healthcheck expects unauthenticated /health to return401. That establishes liveness; authenticated database health requires a bearer token and X-Organization-ID.

## Kernel requirement and TrueNAS limits

Real CLI execution requires enabled Landlock ABI6 plus compatible seccomp. Native Linux CI45443705905 passes the mandatory enforcement probe and both pinned vendor versions/logged-out local status. Actual account login and provider replies remain unverified.

The tested Docker Desktop LinuxKit kernel has CONFIG_SECURITY_LANDLOCK unset. Its helper correctly returns sandbox_unavailable; working UI/API/mock tasks do not make real execution available there. Do not select privileged mode or a relaxed policy to bypass that result.

COULD NOT TEST: an actual TrueNAS Custom App, its dataset mapping, kernel/security configuration, GPU passthrough or real provider login. Before using real agents on the destination machine, run `scripts/smoke-isolated-clis.py --require-enforcement` against the built helper in that deployment environment. Keep provider profiles isolated and initialize their login through the owner-bound API. No version-specific TrueNAS manifest or claim of TrueNAS compatibility is supplied.

Online database backups use serverctl backup. Complete recovery additionally requires that same deployment's application key and profile state; a database-only backup does not contain them. Stop the deployment before a filesystem snapshot of its entire data volume. See [organization deployment](organization-deployment.md) for separation and recovery limits.
