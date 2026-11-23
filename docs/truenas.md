# Docker / TrueNAS development notes

## Verified on Docker Desktop

2026-11-23: started Desktop via its CLI; Docker 29.0.1 / linux aarch64 / LinuxKit 6.12.54. `docker build -t botbook:dev .` succeeded. Image digest: `sha256:18e39a03f0a8bdf0d762800f4339fa0f3177f39478cbc47b1813f085026724e2` (mock/identity/MFA milestone b454374).

`python3 scripts/smoke-docker.py` passed: fresh owner setup, persistent named /data volume, PUID/PGID 12345/12346, read-only root filesystem, no published ports/extra privileges/daemon socket, queue restart, mock answer over SSE, configured image healthcheck, online backup and audit verification. Credentials travel on stdin, not command arguments or logs. The smoke removes only its own test volume/container. Linux/x86_64 CI now has a separate container build/smoke job; its result must be checked separately.

`docker compose config --quiet` passed. `python3 scripts/smoke-compose.py` also passed against Compose 2.40.3: the repository service with a disposable named volume, network_mode=none, read-only root and test UID/GID. It verifies localized wizard setup, default-off channels, mock SSE, graceful restart, persistent task state and audit, then removes its own project/volume. The override is validated before launch to ensure the repository's bind mount is replaced. This proves the service boots through Compose; Linux host networking and a TrueNAS Custom App remain unverified. The Docker Desktop ARM64 result does not establish TrueNAS hardware/kernel compatibility.

## Runtime layout

One Debian image contains botbookd and serverctl, with a mock driver. It does not bundle functioning Claude/Codex runners yet. DATA_DIR defaults to /data; the mount contains databases, the private application key and local organization metadata. PUID/PGID default to 1000/1000; accepted numeric values are 1–60000. Root entrypoint adjusts ownership below DATA_DIR, then drops identity with setpriv/no-new-privileges. Match the dedicated dataset's intended owner IDs.

Linux operator workflow (host-network variant remains unverified):

```sh
docker compose build
docker compose run --rm --no-deps botbook serverctl wizard sl
docker compose up -d
docker compose exec --user 1000:1000 botbook serverctl verify-audit
```

The example uses Linux host networking because this development daemon rejects non-loopback listeners. Remote access/TLS design and a TrueNAS manifest remain pending. No Docker socket, sibling containers, GPU, global CLI credentials, broad capabilities or seccomp relaxation are configured.

The image healthcheck expects unauthenticated /health to return 401; that is liveness, not authenticated database readiness. Authorized health requires bearer token and X-Organization-ID.

The latest image/gateway smoke also verifies wizard reinitialization denial and graceful stop exit code zero. Container tests send no provider/model requests. The CI container job now runs both direct Docker and isolated Compose smokes.

## Per-agent isolation remains unresolved

The required Landlock and bubblewrap policies failed on this Desktop VM; even a controlled diagnostic seccomp removal did not make them pass. See docs/spikes/sandbox-in-docker.md. Never enable real CLI runs by treating mock/container success as a sandbox proof. Re-run the probe against the intended TrueNAS kernel before selecting the actual runner policy.
