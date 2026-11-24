# Botbook

Rust backend for a self-hosted multi-agent server. **Development build; real CLI execution requires a supported Linux sandbox and an isolated user login.** No web UI is included. Progress, external prerequisites and unimplemented features are tracked in [docs/PROGRESS.md](docs/PROGRESS.md) and [docs/QUESTIONS.md](docs/QUESTIONS.md).

Current capabilities: per-organization SQLite WAL, password/token login and TOTP MFA, role checks, durable tasks/approvals/rejection and queue/history discovery, SSE replay, audit verification, online backups, personal provider profiles/onboarding, sessions/context, execution usage observations, optional text endpoints, mechanical operations, localized setup, shared agent instructions, organization/group chats, bounded proactive collaboration and manual HTTPS organization messages. Optional Telegram ingest/replies includes durable delivery recovery.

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

The API binds to `127.0.0.1:8080`. Non-loopback binding is rejected in this development build. Setup is local and refuses a second initialization. Claude/Codex credentials are not imported. No model requests were made during fixture verification. Configured real CLI tasks run only after the host isolation and profile subscription/login checks pass.

```sh
sh scripts/check-core.sh  # fmt, clippy, tests, deny, build, process/HTTP smoke
sh scripts/gate-f1.sh     # core + Docker acceptance, explicitly using mock replies
cargo run -p botbook-daemon --bin serverctl -- verify-audit
cargo run -p botbook-daemon --bin serverctl -- backup
```

Setup/admin credentials are supplied via stdin, never command arguments. Setup and add-user return a token once to stdout; do not redirect that output into shared logs. See [docs/api.md](docs/api.md) for requests and [docs/truenas.md](docs/truenas.md) for container limitations. Docker Desktop ARM64 runtime and isolated Compose boot smokes passed; Linux host networking and TrueNAS remain unverified. Per-agent Linux isolation probes failed on this Desktop kernel.

## Boundaries

Claude/Codex invocation, Linux sandbox and owner-bound browser onboarding are implemented; actual account/model behavior and unsupported-host execution remain unverified. Other channel integrations, runtime profile fallback, advanced delegation and automation remain incomplete. Telegram is disabled until an administrator configures and explicitly activates it; only fake/local transport tests have run. See [channel activation and uncertainty resolution](docs/channels.md). The [pure routing policy](docs/router.md) is tested groundwork; the daemon still uses the captured profile and real CLI drivers fail closed when host/login requirements are missing. Only the initialized primary organization's queue is processed. A recovered running task can execute again; execution is at-least-once. No business-specific bots are included.

The supplied guide is saved verbatim in [docs/implementation-guide.md](docs/implementation-guide.md). Its separately referenced Slovenian `docs/nacrt.md` has not been supplied. No project license has been selected.

Application encryption key `DATA_DIR/vault.key` is required to restore encrypted TOTP secrets; SQLite-only backups do not contain it. See the identity/MFA API and backup limits in docs/api.md.

## Attach your UI

The image includes a gateway on port 8090 and serves your compiled public files from DATA_DIR/ui. Compose publishes only 127.0.0.1:8090. Follow [UI/login/provider connection contract](docs/ui-integration.md) and [one organization per machine](docs/organization-deployment.md). Each paid profile belongs to one human; credentials are never copied between machines/profiles. Real execution fails closed on kernels lacking Landlock ABI6; the tested Docker Desktop LinuxKit build lacks it.

## Agent collaboration

[Organization and group chat](docs/collaboration.md), shared instructions and bounded proactive queue dispatch are implemented. Automatic work requires explicit policy and personal-profile consent. [Separate organization deployments](docs/organization-deployment.md) keep data and credentials independent. [Manual HTTPS bridges](docs/organization-bridges.md) provide explicit sending and local review with dedicated receiver credentials; their latest verification is recorded in [progress](docs/PROGRESS.md).

## Text endpoint profiles

[OpenAI-compatible endpoint profiles](docs/endpoints.md) support explicit local loopback servers or HTTPS API-key services. They default off and belong to one human; paid API use requires explicit consent. The HTTP client handles text data without launching local code. Runtime status describes configuration eligibility, while actual model availability and budgets remain unverified.
Owner-only [central diagnostics](docs/diagnostics.md) aggregates typed error metadata from explicitly configured machines over HTTPS. It includes durable local backlog, source-bound credentials, request-ID correlation and a UI contract; forwarding is off by default. The supplied frontend can use these APIs without exposing prompts, credentials or raw provider diagnostics.
