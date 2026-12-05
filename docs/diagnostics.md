# Central diagnostics for multiple machines

Every installation running this build records operational metadata locally. An explicitly configured installation can forward its own records to one collector; the collector's server owner can view combined records through the API. This is operational diagnostics, not agent conversation forwarding or third-party telemetry. Deploy this build on every participating machine. Older versions do not acquire instrumentation remotely.

## Coverage and privacy

Recorded events include API failures (including framework rejections), queued-task/driver failures, channel and manual-bridge transport failures, daemon startup/shutdown/fatal errors, command failures, Rust panics after executable initialization, diagnostic forwarding failures and supervised gateway failure. Every routed application API response has a newly generated `X-Request-ID`; client-supplied IDs are ignored. Error records include that ID, route category, HTTP method/status and handler duration. Duration ends when response headers are ready, not when an SSE stream finishes.

Records contain typed event/severity/error codes, UUIDs and times. They contain no arbitrary message, request body, raw URI/query/header, prompt, answer, CLI stderr, panic payload or backtrace. Remote records use the same strict schema; unknown fields are rejected. Existing task/session/audit APIs retain their independent permissions. The owner can correlate a task ID with those authorized views. Display all received metadata as data, never HTML or executable instructions.

Local events are in `DATA_DIR/diagnostics/events.sqlite`, separate from organization transactions, using WAL and a versioned schema. Node identity persists there across restart. Use a distinct fresh DATA_DIR for every installation; do not clone live credentials/node identities between machines.

Retention is at most 14 days by collector receipt time, with 10,000 retained local events and, separately, 10,000 retained events received from other nodes, so received events never evict local ones. Within each of the two, informational/warning entries have a 2,000-entry cap so warning floods cannot evict every error. SQLite's main-file page cap is 32 MiB; WAL checkpointing and journal-size settings bound normal growth but are not a strict total-filesystem quota. Writes wait at most 50 ms for SQLite locks; HTTP logging has eight concurrent slots. Failures increment `dropped_since_start` and emit one fixed, redacted stderr fallback per process. A journal write failure does not change the API/business result. Retention pruning is intentional and is not counted as a write failure.

## Owner UI contract

All management/view routes are under `/v1/orgs/{org}/diagnostics`, require the primary installation organization's owner role plus admin scope and revalidate the current token. Another organization owner and ordinary administrators/readers cannot access the server-wide view. Responses are `Cache-Control: no-store`.

- `GET /diagnostics?before=...&limit=50&node_id=...&kind=task_failure&severity=error` returns `{node_id,events,next_before,retained_events,dropped_since_start,retention_days,max_events}`. Limit is1–100, cursor is exclusive, and filters are strict typed values. Filtering happens before pagination.
- Each row has `sequence`, `received_at`, `remote`, `clock_skew` and `event`. Event includes stable `id`, originating `node_id`, untrusted source `occurred_at`, kind/severity/error and optional organization/task/request IDs plus HTTP metadata. `clock_skew` flags source time more than five minutes from receipt; it does not discard a machine's logs because its clock is wrong.
- `GET /diagnostics/grants` lists up to100 receiver grant metadata records, including source organization/node IDs, expiry, revocation and `last_received_at`.
- `GET /diagnostics/target` returns null or metadata `{origin,collector_node_id,enabled,authorization_valid,revision,acknowledged_sequence,custom_ca}`. Credentials and certificate contents are not reflected.

For the UI, show a machine list and last-seen time, filters/paged event table, request-ID copy button and forwarding configuration. Poll the newest page, deduplicate by `(event.node_id,event.id)`, and use `next_before` for older records. Enabled sources emit a heartbeat every30 seconds while authorized. A stale last-seen value means the collector has not heard from the source; it does not distinguish power loss, network loss or a stopped process. Show storage drops/retention limits and forwarding authorization explicitly. Use the `diagnostics_*` keys from both i18n catalogs. A frontend has not been generated; this is the contract for the owner's supplied UI.

## Connect each source to the collector

1. On each source, sign in as its owner and GET its diagnostics page to obtain the persistent `node_id`; retain its organization ID.
2. On the collector, its owner POSTs `/diagnostics/grants` with `{source_node_id,source_organization_id,lifetime_seconds}`. Lifetime is60–2592000 seconds and has its own expiry independent of the interactive UI session. Response201 delivers `{grant,credential}` once with no-store. Store that credential privately; it is never returned again. At most100 active grants are allowed.
3. On the source, its owner PUTs `/diagnostics/target` with `{origin:"https://collector.example",collector_node_id,credential,enabled:false,expected_revision:0}`. `collector_node_id` is the collector's own diagnostics node ID. Optionally include a public `ca_pem` bundle for a privately issued certificate. The credential is encrypted with organization/collector identity binding. `authorization_valid` reports the configuring user's current owner role, not collector health. Origin must be an HTTPS origin without userinfo, path, query, fragment or port0. The initial default is disabled.
4. Explicitly enable using a full PUT, resupplying the credential, with the returned `expected_revision`. Every replacement increments revision and resets the local acknowledgement cursor, so retained backlog can be replayed safely to a new target. An in-flight old-target receipt cannot advance the new target's cursor. Changes normally take effect on the next cycle; a previous failure can delay this by up to30 seconds.
5. Confirm new remote rows and `last_received_at` on the collector, and an advancing acknowledgement cursor on the source. No events received from other nodes are forwarded again. A source sends only its own local records, in batches of at most50/40 KiB, normally every2 seconds. The collector accepts at most120 batches per grant per minute and four concurrent ingest operations.

The receiver endpoint is `POST /v1/diagnostics/ingest`, authenticated only by a dedicated node/org-bound diagnostic grant. Ordinary owner/API tokens do not authorize ingest; a diagnostic credential cannot log in, read diagnostics or execute tasks. Grant expiry/revocation and its issuing user's current owner role are rechecked on receipt. The configuring source user must independently remain an owner. Explicit service configuration survives normal UI logout and interactive token rotation/expiry; removing the owner role, revoking a receiver grant or disabling the source target stops the corresponding authority. Receiver grants expire after their explicitly chosen lifetime and must be renewed. Collector control changes and received batches have audit records. A receipt is returned only after control audit commit; if a crash occurs between the diagnostic journal and audit commit, retry can encounter already retained events.

Revoke a receiver grant with `DELETE /diagnostics/grants/{grant}`. Disable a source through a full target PUT with `enabled:false`. A request already issued can finish; revocation/disable does not recall records already delivered.

## Transport and failure recovery

TLS validates certificate chain and hostname. No redirects, system proxies, implicit HTTP downgrade, decompression or client-library retries are enabled. Connect timeout is5 seconds and request/body timeout10 seconds; receipts are limited to4 KiB and bound to batch and collector IDs. Source errors never include remote response bodies or credentials.

The supervised source worker retries failed batches after30 seconds. This is safe because metadata event IDs are stable and the receiver deduplicates retained `(node_id,id)` pairs. Local backlog and acknowledgement cursor survive source/collector restart. Delivery is at least once within retained history, not exactly once forever: pruned/expired records cannot be recovered, and unavailable/full disks can lose new records. Collector grants and encrypted source target configuration remain in their organization WAL database; these controls use versioned migration017.

This does not monitor arbitrary OS/hardware/third-party programs. SIGKILL/OOM, power loss, failures before DATA_DIR can be opened, memory corruption and code paths that never report an error cannot reliably emit a record. The owner should also monitor stale heartbeats and Docker health. Raw gateway diagnostics are suppressed; its supervisor records a fixed redacted failure instead. Docker stdout/stderr logging rotates locally (10 MiB ×3 files); those local Docker logs are not automatically imported into the central journal. No diagnostic delivery is possible while both the source process and an external monitor are down.

## Docker, UI and external access

The existing image contains this instrumentation and sender; forwarding remains off until explicitly enabled. Compose retains read-only root, private DATA_DIR and host-loopback gateway publishing. No router, firewall, DNS or public deployment was changed. The user will configure Docker/external access.

Supply public compiled UI assets under DATA_DIR/ui, following [UI integration](ui-integration.md). The API and UI share the gateway origin, so cross-origin access need not be enabled. For eventual Internet access, terminate HTTPS at a trusted reverse proxy and forward only its TLS entry point; do not expose raw API8080 or plaintext gateway8090 publicly. `docker/Caddyfile.https.example` is an optional **host-side** template with DATA_DIR certificate storage, no admin API and SSE forwarding. Set the real public hostname and a dedicated owner-only DATA_DIR for the host proxy yourself; the proxy does not need the application's organization/profile credential directories. Offline validation is tested; real DNS, certificate issuance/renewal, router forwarding and physical remote hosts remain untested. Automatic HTTPS and storage behavior follow the official [Caddy HTTPS](https://caddyserver.com/docs/automatic-https) and [global options](https://caddyserver.com/docs/caddyfile/options) documentation.

## Verification

Store/API tests cover owner isolation, strict metadata, correlation, redaction, panic responses, retention/contention, symlink refusal, encryption, revision binding, grant purpose/revocation/current authority, receiver rate limit and idempotent ingestion. `scripts/smoke-diagnostics.py` runs three real daemons with a temporary verified HTTPS proxy, including lost receipts, retry, revocation/regrant, offline backlog and restart. `scripts/smoke-diagnostics-docker.py` runs three packaged nonprivileged instances with separate data volumes on one private internal Docker network, with no published ports or provider calls. These simulate multiple machines on one test host; they do not establish that every physical server/architecture works.

## Container logs

`docker logs` carries one JSON object per line on stderr. `kind":"lifecycle"` records cover process boundaries. `"kind":"log"` records add:

- `http_request`: every write, every 4xx/5xx and every request slower than 2 s (route template, status, duration, request id). The expected 401 health probe is skipped.
- `task_claimed`, `task_run_finished`, `task_deferred`, `task_route_advanced`, `task_route_unavailable`, `task_result_rejected`.
- `model_request`, `model_response`, `model_request_failed`, `model_response_rejected`, `model_tool_turn_rejected` (response shape only).
- `model_error_body`: the first 500 bytes of an error response, for local endpoints only.

Credentials, headers, query strings, prompts and answers are never logged.

## Sandbox events

- `cli_warm_pod_start`: a profile's warm pod was requested (`profile_id`, `started`).
- `cli_task_sandbox`: a CLI task started; `warm` says whether the warm pod took it.
- `provider_login_finished`: a Claude sign-in ended (`signed_in`, pod `phase`, redacted `detail`).
- `desktop_create_refused`: the cluster refused a desktop `deployment` or `service`.
- `cli_sandbox_cleanup` / `cli_sandbox_cleanup_failed`: sandbox pods removed at start or shutdown (`pods`).
