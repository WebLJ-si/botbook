# F4 health and readiness contract

## Guide requirement and current behavior

The implementation guide lists health as part of F4 observability. This packet audits the current health paths on the F4 dashboard-refresh base. It adds no endpoint or runtime behavior because process liveness and dependency readiness do not yet have an agreed scope.

- The image `HEALTHCHECK` sends an unauthenticated request to `/health` and considers HTTP `401` healthy. This is a process/HTTP liveness probe: the API route was reached and the auth boundary answered. It does not establish that an organization database, queue worker, scheduler, or provider is ready.
- The authenticated API `GET /health` requires a bearer token and `X-Organization-ID`. It opens that organization's store, authenticates the token, and checks non-guest read access. Its fixed response is `{"status":"ok","driver":"mock","production_ready":false}`. It does not inspect queue-worker state, task backlog, provider reachability, or optional channel/mail integrations.
- The existing response contains no database paths, tenant IDs, provider errors, credentials, or resource values. `/metrics` is a separate owner-authenticated, fixed-cardinality process scrape and is not a readiness check.
- The organization databases are separate. An authenticated health request therefore says something about the selected organization and principal, not every organization's store. Probing every organization would introduce unbounded work and broader cross-tenant status disclosure unless carefully capped and separately authorized.
- There is no `/readyz` endpoint or explicit startup/draining readiness state. Optional providers and channels can be disabled, so treating their absence as a server failure would contradict their default-off behavior.

Source evidence: `Dockerfile` healthcheck; `crates/api/src/lib.rs::health` and `db`; `crates/api/src/lib.rs` health-route tests; `docs/api.md`; `docs/truenas.md`; `docs/spikes/f4-observability-metrics.md`.

## Decisions required before implementation

1. **Probe split and status:** Keep the current unauthenticated `/health` 401 contract, or introduce a distinct constant-response `/livez` that returns 200? If changing the existing image check, update all Compose/TrueNAS and smoke contracts together.
2. **Readiness scope:** Is readiness process-wide, per organization, or an operator-only aggregate? A global all-organization probe could scale with tenant count and disclose which tenant stores are unavailable.
3. **Required components:** Which daemon services are critical for readiness (API, task queue worker, scheduler, database migration state)? Optional drivers, channels, IMAP and SMTP should not be mandatory while disabled; decide whether enabled optional modules affect readiness.
4. **Lifecycle:** Should the process report not-ready during initialization or graceful shutdown/draining? Which existing supervisor state is authoritative, and how quickly must readiness change?
5. **Authorization and output:** Which network boundary and identity may read readiness? Keep responses to fixed status codes/enums; no tenant names/IDs, paths, credentials, provider errors, raw dependency messages, queue contents, or per-tenant labels.
6. **Probe cost and staleness:** Choose bounded read-only checks, timeout/cache limits, and polling intervals. Do not add write probes, migrations, provider requests, or a scan of every tenant on each health request.

Until these are decided, preserve the current liveness check and authenticated per-organization health behavior. Do not claim that `/health` proves general readiness or production readiness.

## Future acceptance tests

After policy selection, tests should prove: (a) liveness remains constant and content-free under normal operation and does not open tenant databases; (b) authenticated organization health rejects missing/invalid credentials and cross-organization access without exposing error details; (c) the selected readiness scope changes only for the agreed critical component states; (d) disabled optional integrations do not fail readiness; (e) initialization/shutdown transitions follow the chosen lifecycle; (f) probes remain bounded under many organizations and return no filesystem paths, tenant identifiers, provider diagnostics, queue/task data, or credentials; and (g) Docker/Compose/TrueNAS healthchecks match the selected status contract.

No health endpoint, database probe, migration, network call, or Docker check was run or changed by this design packet. Health/readiness implementation remains NOT DONE pending the decisions above.
