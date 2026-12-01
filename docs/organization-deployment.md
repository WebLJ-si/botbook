# One organization per machine

Run one Botbook instance with one primary organization on each organization's machine. Each instance owns its Docker project, deployment node ID, data volume, application key, users, audit history and provider profiles. The node ID is recorded as the container hostname and Docker label `org.botbook.node-id`; this configuration provides independent deployments.

`compose.organization.yaml` is a standalone alternative to `compose.yaml`. Its required variables prevent accidentally selecting an unnamed shared project or data volume. Use a different project, node ID and volume on every machine. The container keeps `DATA_DIR=/data`; the uniquely named volume supplies that directory for the selected organization.

## Configure the machine

Create an operations environment file outside the repository. It contains deployment identifiers only:

```dotenv
BOTBOOK_PROJECT=botbook-acme
BOTBOOK_NODE_ID=acme-node-01
BOTBOOK_DATA_VOLUME=botbook-acme-node-01-data
BOTBOOK_UI_PORT=8090
BOTBOOK_IMAGE=botbook:dev
PUID=1000
PGID=1000
```

Use lowercase letters, numbers and hyphens in project/node identifiers. Keep passwords, access tokens and provider credentials out of this file. The example file path below is `/srv/botbook/acme.env`; substitute the local operations path on that machine.

`BOTBOOK_NODE_ID` labels the Docker deployment. The API's immutable `/node` binding uses a separate UUID, configured after initialization and exchanged with the other administrator when setting up a bridge. Docker labels do not authenticate bridge requests.

From the repository root, build and initialize the instance:

```sh
docker compose --env-file /srv/botbook/acme.env -f compose.organization.yaml build
docker compose --env-file /srv/botbook/acme.env -f compose.organization.yaml run --rm botbook serverctl wizard en
docker compose --env-file /srv/botbook/acme.env -f compose.organization.yaml up -d
```

Choose `sl` for the Slovenian wizard. Enter the organization name, owner account and password interactively. The wizard returns a one-time initial bearer token; store it through the organization's normal credential process. Later browser logins use the owner username/password and an MFA code when enabled.

## Attach the organization's UI

Copy only the built public UI assets into this deployment's `/data/ui`, with `index.html` at its root. Use regular files; the gateway rejects symbolic links at startup. For example, from the directory containing this UI's build output:

```sh
docker compose --env-file /srv/botbook/acme.env -f /path/to/botbook/compose.organization.yaml cp ./dist/. botbook:/data/ui
docker compose --env-file /srv/botbook/acme.env -f /path/to/botbook/compose.organization.yaml restart botbook
```

Open `http://127.0.0.1:8090`. Until custom UI assets are installed in `/data/ui`, the gateway serves the web UI built into the daemon. SPA routes use `index.html`; `/v1/*` and `/health` proxy to the daemon on container loopback.

The UI uses relative API URLs on this same origin:

1. `POST /v1/auth/login` with JSON `{"username":"…","password":"…","code":"…"}`; omit `code` when MFA is disabled.
2. Read the bearer token and token metadata from the JSON response, and the authenticated organization UUID from `X-Organization-ID`.
3. Fetch `GET /v1/orgs/{organization_id}/auth/me` with `Authorization: Bearer …` to obtain the actor's role, effective scope and organization metadata.
4. Include that bearer header on organization API calls. Read task SSE with streaming `fetch()` so the authorization header is present.

Same-origin operation needs no CORS configuration. Only host loopback port 8090 is published by default. A remote user's machine can reach it through an explicitly configured SSH tunnel, for example `ssh -L 8090:127.0.0.1:8090 operator@organization-machine`. A separately administered authenticated HTTPS reverse proxy is another deployment choice; configure it explicitly before exposing the service beyond that machine.

## Keep organization state separate

Initialize and log in to provider profiles independently on the destination machine using Botbook's isolated profile onboarding. Do not copy desktop credential directories, provider sessions, access tokens, application keys or another organization's data volume between deployments. Mount no Docker socket or host credential directory. Neither Compose file enables privileged mode, host networking or additional capabilities.

Use `serverctl backup` for online SQLite backups. A complete recovery also needs that same deployment's application key and profile state, handled by the organization's backup procedure. Stop the stack before a filesystem-level snapshot of the whole volume. Restore to the same organization's replacement instance, with other copies stopped, to avoid concurrent use of the same authority.

```sh
docker compose --env-file /srv/botbook/acme.env -f compose.organization.yaml exec botbook serverctl backup
docker compose --env-file /srv/botbook/acme.env -f compose.organization.yaml exec botbook serverctl verify-audit
docker compose --env-file /srv/botbook/acme.env -f compose.organization.yaml stop
```

`down` preserves the named volume. `down --volumes` deletes this organization's persistent data and should be reserved for deliberately disposable instances.

## Verification and current execution requirement

The Docker, Compose and same-origin gateway smokes use fresh disposable volumes, synthetic UI assets and mock tasks. They exercise login, authorization, SSE, restart and cleanup without provider requests. Their success establishes the backend/browser packaging path.

`python3 scripts/smoke-organization-compose.py` also passes two concurrent projects using this standalone manifest, separate environment files/volumes/networks and ephemeral loopback ports. It verifies independent organization logins, node/charter state, token rejection across instances, mock task/SSE flow and restart persistence. Removing one disposable deployment leaves the other healthy. Both test projects and their volumes/networks are removed afterward. This is a local isolation test; actual separate machines remain untested.

Real Claude/Codex execution additionally requires successful isolated provider login and a successful `botbook-sandbox --probe` on the destination Linux kernel. The observed Docker Desktop LinuxKit kernel reports `sandbox_unavailable`; the application must keep real execution disabled there. Test the actual destination machine without privileged mode or a relaxed seccomp policy.

For explicit messages between separate organizations, configure the [manual HTTPS bridge](organization-bridges.md) on both instances and provide an independently administered HTTPS endpoint. The deployment file does not configure this endpoint, share organization state or synchronize credentials.

Configuration follows Docker's documented [project isolation](https://docs.docker.com/compose/how-tos/project-name/), [required environment interpolation](https://docs.docker.com/reference/compose-file/interpolation/) and [named volume behavior](https://docs.docker.com/reference/compose-file/volumes/).
