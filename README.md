# Botbook

Rust foundation for a self-hosted multi-agent server. **Development only; mock driver only. F1 is incomplete.** No web UI is included. Progress, external prerequisites and unimplemented features are tracked in [docs/PROGRESS.md](docs/PROGRESS.md) and [docs/QUESTIONS.md](docs/QUESTIONS.md).

Current capabilities: per-organization SQLite WAL, password/token login and TOTP MFA, role checks, durable tasks/approvals/rejection, SSE replay, audit verification, online backups, isolated profile metadata, sessions/context, mechanical operations, localized first-run wizard and optional Telegram ingest/replies with durable delivery recovery.

## Run locally

Requires Rust 1.99.1, Python 3 and cargo-deny 0.21.0. From the repository:

```sh
cargo build --workspace
export DATA_DIR="$PWD/data"
cargo run -p botbook-daemon --bin serverctl -- wizard en
# Answer the setup prompts; terminal passwords are hidden. Use sl for Slovenian.
# Save the returned organization_id and token securely; tokens expire after 30 days.
cargo run -p botbook-daemon --bin botbookd
```

The API binds to `127.0.0.1:8080`. Non-loopback binding is rejected in this development build. Setup is local and refuses a second initialization. Claude/Codex credentials are not imported. No model requests are made.

```sh
sh scripts/check-core.sh  # fmt, clippy, tests, deny, build, process/HTTP smoke
sh scripts/gate-f1.sh     # deliberately nonzero while mandatory F1 features are missing
cargo run -p botbook-daemon --bin serverctl -- verify-audit
cargo run -p botbook-daemon --bin serverctl -- backup
```

Setup/admin credentials are supplied via stdin, never command arguments. Setup and add-user return a token once to stdout; do not redirect that output into shared logs. See [docs/api.md](docs/api.md) for requests and [docs/truenas.md](docs/truenas.md) for container limitations. Docker Desktop ARM64 runtime and isolated Compose boot smokes passed; Linux host networking and TrueNAS remain unverified. Per-agent Linux isolation probes failed on this Desktop kernel.

## Boundaries

Real Claude/Codex execution, sandbox integration, other channel integrations, runtime profile fallback, collaboration and automation remain incomplete. Telegram is disabled until an administrator configures and explicitly activates it; only fake/local transport tests have run. See [channel activation and uncertainty resolution](docs/channels.md). The [pure routing policy](docs/router.md) is tested groundwork; the daemon still uses the captured profile and real CLI drivers fail closed. Only the initialized primary organization's queue is processed. A recovered running task can execute again; execution is at-least-once. No business-specific bots are included.

The supplied guide is saved verbatim in [docs/implementation-guide.md](docs/implementation-guide.md). Its separately referenced Slovenian `docs/nacrt.md` has not been supplied. No project license has been selected.

Application encryption key `DATA_DIR/vault.key` is required to restore encrypted TOTP secrets; SQLite-only backups do not contain it. See the identity/MFA API and backup limits in docs/api.md.
