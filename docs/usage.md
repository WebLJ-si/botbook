# Execution observations

The server journals each queue claim as a separate execution attempt. A claim can fail a login check, wait for a busy profile or be interrupted before a provider request. Attempt counts are therefore not counts of billable model requests.

Each entry freezes the task, agent, profile and driver identifiers. It contains start/finish timestamps, lifecycle state, measurement source and optional token counts. It does not copy prompts, answers, provider diagnostics, account identities or credentials.

States are `running`, `completed`, `failed`, `deferred` and `interrupted`. Startup marks unfinished attempts interrupted before recovering tasks. Reexecution creates another attempt and preserves earlier entries. Task completion/failure/deferral and attempt finalization share a database transaction, including collaboration replies.

## Observed values and unknowns

- Mock and mechanical work use `measurement: not_applicable`, with null token values.
- CLI and endpoint work start with `measurement: unavailable`. A successful Codex or compatible HTTP result can supply explicitly reported input, cached-input and output counts through the bounded driver decoder. Those become `provider_reported` observations. Claude currently supplies no parsed token observation.
- Observed counts are committed before answer publication. A later publication failure or process interruption does not erase an already recorded observation. Repeating an identical observation is idempotent; changing it conflicts. Terminal attempts cannot be rewritten.
- `quota_percent` remains null because token counts do not establish remaining subscription quota. `cost_eur` is an estimate only when provider-reported tokens and an explicit administrator-configured profile price schedule were both captured; attempts store the immutable rate revision and values used. Rates are decimal EUR per million tokens and estimates round to six decimal places. The estimate is not provider billing truth. Missing observations or schedules stay null and never become zero consumption.

The ledger starts at schema 013. Older completed tasks are not backfilled with invented measurements. A retry can incur additional provider work; this ledger does not change the queue's at-least-once execution semantics or guarantee complete accounting after a crash before a measurement is received.

## API

All routes below require a current general administrator token with admin scope:

| Route | Scope |
| --- | --- |
| `GET /v1/orgs/{org}/profiles/{profile}/usage` | Attempts for the captured profile |
| `GET /v1/orgs/{org}/agents/{agent}/usage` | Attempts for the agent, across profile handoffs |
| `GET /v1/orgs/{org}/profiles/{profile}/pricing` | Current explicit rate schedule and revision; an unconfigured profile returns revision zero and null rates |
| `PUT /v1/orgs/{org}/profiles/{profile}/pricing` | Set rates with `expected_revision`; admin only, audit logged |

Rate fields are decimal strings with at most six fractional digits: `input_eur_per_million`, `cached_input_eur_per_million`, and `output_eur_per_million`. Cached tokens are priced at the cached-input rate instead of the ordinary input rate. A rate change affects only attempts started afterward; earlier attempts retain their rate snapshot and computed estimate.

Responses contain `attempts` in descending sequence order and `next_before`. Supply `?before=<next_before>` for older records. A page contains at most 100 entries; null next_before means there are no older entries in that snapshot. Unsupported query fields and nonpositive cursors are rejected. These are recorded attempts, not lifetime totals, budget enforcement or a completed runtime fallback feature.

## Verification scope

Store/API tests cover interruption/reexecution, profile deferral, preserved observations after failed publication, revisioned pricing, snapshot immutability across rate changes/restart, cost arithmetic, audit rollback, bounded pagination and current authorization. The Codex subprocess fixture verifies that reported counts reach the driver result; the real-process mock smoke verifies per-profile/per-agent API records and durable restart. Prices and token observations are operator-configured/synthetic; no provider billing truth or quota is claimed.
