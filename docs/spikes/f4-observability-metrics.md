# F4 bounded API process metrics

## Requirement and current boundary

The implementation guide requests “observability (metrics, health, structured logs)” in F4. The API already has an authenticated `/health` route and bounded metadata-only HTTP failure diagnostics. This slice adds an authenticated Prometheus text exposition at `GET /metrics` for a minimal process-level signal.

## Exposed measurements

- `botbook_http_requests_total`: routed HTTP responses by a fixed method allowlist (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS`, `HEAD`, `OTHER`) and fixed status class (`1xx` through `5xx`, or `other`). Unknown methods collapse into `OTHER`; no raw method string, exact status code, URL, organization, principal, task, request ID, query, header, body, or error value becomes a label.
- `botbook_http_response_duration_seconds`: one process-wide histogram with fixed inclusive buckets at 5, 10, 25, 50, 100, 250, and 500 milliseconds, then 1, 2.5, 5, and 10 seconds plus `+Inf`. It has no method, route, or tenant labels. The sum is rendered from a nanosecond accumulator.
- `botbook_process_uptime_seconds`: process uptime from API router construction.

Counters are in-memory atomics shared by clones of the router state. They reset when a new API process starts and are not written to SQLite. Scrapes are excluded from the request counter so polling does not change the response it reads. The route requires a valid bearer token, `X-Organization-ID`, and the server-owner role because the counters aggregate the whole API process across organizations. Responses use `Cache-Control: no-store`.

The middleware measures elapsed time through response construction and the existing diagnostics handling, before returning the response object. Long-lived SSE responses therefore measure only setup/headers, not stream duration. Bucket tests cover exact boundaries and cumulative counts; a concurrent-increment test checks counter/histogram aggregation. This endpoint does not expose queue age, active work, dependency health, retries, resource saturation, or per-route breakdowns. It does not replace diagnostics logs or the authenticated health check.

## Boundaries and validation

No dependency or schema migration is required. The endpoint has 48 method/status counter series, 12 fixed histogram buckets plus sum/count, and one uptime gauge: 63 time series in total regardless of request traffic. The only database access is the existing authentication/role check; reading or scraping metrics does not write a metrics row or audit event. Failed requests still follow the API's existing diagnostics middleware behavior.

The focused gate is `scripts/gate-f4-observability.sh`. Tests cover unknown-method collapse, scrape stability, exact histogram boundaries, concurrent aggregation, owner-only access, no-store headers, fixed series count, and absence of path/tenant values in the output. Workspace Cargo checks and gates are reported separately; the focused source selectors alone do not verify runtime behavior.

## Open deployment choices

- Should a future collector use a dedicated scrape identity instead of an existing server-owner bearer token?
- Are the provisional response-time bucket boundaries useful, given that SSE measurements cover stream setup rather than stream lifetime?
- Which daemon worker/queue saturation measurements are needed before calling observability complete? Do not add dynamic labels or task-level dimensions.
- Should a reverse proxy or deployment-level network policy restrict the scrape route? The API does not make `/metrics` public; its default loopback deployment and owner authentication remain in force.

Until those choices and operational tests exist, this is an initial process metrics slice, not a full observability implementation or an availability/SLO guarantee.
