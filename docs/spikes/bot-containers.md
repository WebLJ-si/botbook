# S4 — Optional sibling containers (PARTIAL)

Docker 29.0.1 Linux/aarch64 is now available after starting Desktop. `docker build -t botbook:dev .` and `python3 scripts/smoke-docker.py` pass for the base mock server image. That smoke creates a disposable named volume, initializes the owner via stdin, uses PUID/PGID 12345/12346, read-only root filesystem, no published ports, no added capabilities/privileged mode/docker.sock, and verifies queue restart, SSE, image healthcheck, online backup and audit. Cleanup removes only the smoke's own container/volume.

Verdict: PARTIAL. Base image verification is not sibling-container orchestration. No daemon Docker API access, HOST_DATA_DIR mapping or remote execution service is implemented. No docker.sock is exposed to the base server; bot containers remain off.

See the [proposed safe sibling-runner design](safe-container-runner.md) for the broker contract, profile-scoped credential boundary, revocable leases, candidate runtimes, and acceptance tests. It is design work only: no runner, `HOST_DATA_DIR` mapping, or target-host validation is implemented. Existing unrelated Docker containers are preserved.
