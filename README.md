# Botbook

A self-hosted server for a team of AI agents. You give each agent a role, send it work from the web app or the API, and approve tasks before they run. Agents run on your own Claude Code or Codex subscription, or on an OpenAI-compatible endpoint (local or with an API key).

Botbook is a development build for personal use. No license has been chosen yet, so there is no grant to reuse or redistribute the code.

## What it does

- Web app (Slovenian and English) built into the server, plus a REST and SSE API (`serverctl openapi`).
- Users and roles, password login with TOTP or passkeys, hash-chained audit log.
- A task queue that survives restarts, with approvals and streamed replies.
- Agents that work together in rooms: one owner per message, delegation, hand-off of files, structured results.
- Schedules, signed webhooks, backup model routes, token usage and budget thresholds.
- Optional Telegram channel, local models (Ollama) and virtual desktops. All are off until you turn them on.

[docs/release-gaps.md](docs/release-gaps.md) lists what is missing or partly done.

## Install

You need Docker on Linux. The published image is `ghcr.io/weblj-si/botbook` (`linux/amd64` only), tagged `latest` and `sha-<commit>`.

Run real Claude or Codex tasks only on a kernel with Landlock ABI 6 (Linux 6.12 or newer) and a compatible seccomp profile, or with the per-profile k3s pod sandbox. Without one of these the app and the mock driver work, and real CLI tasks fail closed.

### Docker Compose

```sh
git clone https://github.com/WebLJ-si/botbook.git && cd botbook
docker compose pull
docker compose run --rm --no-deps botbook serverctl wizard en   # or: wizard sl
docker compose up -d --no-build
```

Open http://127.0.0.1:8090. `compose.yaml` publishes only on the host's loopback address. To build the image yourself, use `docker compose build` in place of `pull`.

The wizard creates the organization and the owner, and prints an access token once. It will not run a second time, and it needs the server to be stopped.

### TrueNAS SCALE

`compose.truenas.yaml` is written for TrueNAS but **has not been tested on a TrueNAS host**.

1. Create a dataset and put its path in the volume line (or set `BOTBOOK_DATA_DIR`). `PUID`/`PGID` default to 568.
2. In a NAS shell, create the owner before starting the app:
   `docker compose -f compose.truenas.yaml run --rm --no-deps botbook serverctl wizard en`
3. Start it with `docker compose -f compose.truenas.yaml up -d`, or paste the file under Apps, Custom App, Install via YAML.

This file publishes port 8090 on **every address of the NAS, over plain HTTP**. Read the security notes first.

See also [TrueNAS notes](docs/truenas.md), [one organization per machine](docs/organization-deployment.md) and [your own UI files](docs/ui-integration.md).

### Connect a model

Sign in, create a profile, and connect it from the web app. Each paid profile belongs to one person, who gives consent and logs in to it; credentials are never copied between profiles. For endpoints see [docs/endpoints.md](docs/endpoints.md). Real provider sign-ins and replies **have not been verified**.

## Update

```sh
docker compose exec --user 1000:1000 botbook serverctl backup   # TrueNAS: 568:568
docker compose pull
docker compose up -d --no-build
```

Add `-f compose.truenas.yaml` on TrueNAS. The database is migrated at start. An older version refuses a newer database, so to go back you need the old image tag and a copy of the data taken before the update.

## Data and backups

Everything is under `/data` (`DATA_DIR`). The server makes a weekly database backup and keeps eight (`BOTBOOK_AUTO_BACKUP=0` turns this off).

A database backup is **not** a full backup. It lacks `vault.key`, which decrypts stored secrets, and the profile logins. For full recovery, stop the server and copy the whole data folder. There is no restore command.

By default, conversations idle for more than 30 days are deleted after the weekly backup step; each agent's three newest are kept, as are those with unfinished work or a Telegram channel. Set `BOTBOOK_SESSION_RETENTION_DAYS=0` under `environment` to keep everything.

## Security notes

- The server has no TLS of its own. For anything beyond a trusted network, put an HTTPS reverse proxy or SSH tunnel in front, and set `BOTBOOK_BIND=127.0.0.1` in the TrueNAS file when the proxy runs on the NAS. Never forward port 8090 to the internet.
- The daemon itself refuses to listen on anything but loopback.
- Do not run the container privileged or with seccomp disabled to get the sandbox working.
- The CLI sandbox allows outbound TCP on port 443 to any host and does not restrict UDP ([details](crates/sandbox/README.md)). It does not prevent data leaving.
- Text from mail, web pages, files and other agents is passed to models as untrusted data. That lowers the risk of prompt injection and does not remove it. Keep approvals on for agents that read such content.
- Do not mount the Docker socket unless you need virtual desktops; it gives control of the host.

## Limits

- One organization per instance is processed, by a single worker.
- A task interrupted by a crash can run twice.
- Not tested: real provider accounts, a real Telegram bot, a real mail server, TrueNAS, GPU passthrough.

## Develop

Rust 1.99.1, Python 3 and cargo-deny 0.21.0.

```sh
sh scripts/check-core.sh   # fmt, clippy, tests, cargo deny, build, smoke tests
export DATA_DIR="$PWD/data"
cargo run -p botbook-daemon --bin serverctl -- wizard en
cargo run -p botbook-daemon --bin botbookd          # http://127.0.0.1:8080
```

More: [API](docs/api.md), [collaboration](docs/collaboration.md), [channels](docs/channels.md), [progress](docs/PROGRESS.md), [open questions](docs/QUESTIONS.md).
