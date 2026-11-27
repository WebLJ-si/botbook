# Botbook UI implementation guide

Date: 2026-11-24. This is the handoff for building the owner's UI against the implemented Rust backend. It is framework-independent and deliberately distinguishes working APIs, environment-dependent behavior and unfinished features. UI text must support Slovenian (`sl`) and English (`en`); code and technical documentation remain English.

## 1. Deliverable and source of truth

Build a real, responsive application connected to the existing API. Reuse the owner's supplied design/components when available. The production deliverable is static compiled public assets, including `index.html`, installed under `DATA_DIR/ui`. The existing gateway serves those assets and proxies `/v1/*` and `/health` to the backend. A browser refresh on a client-side route must work.

The current container does not run a frontend development server, SSR application, server actions or a separate frontend database. Choose a stack that can produce this static deliverable, or explicitly identify the extra deployment work required. Never embed provider credentials or server environment secrets into the bundle.

Authoritative contract, in order:

1. The running backend's authenticated `GET /v1/orgs/{org}/openapi.json`, or `serverctl openapi` without starting a server.
2. The current `crates/api/src/` handlers and `crates/core/src/` DTOs.
3. The feature documents linked below and this guide. If documentation disagrees with executable behavior, record the mismatch and fix it; do not invent a route to make a mockup look functional.

The API appendix at the end was generated from this checkout's OpenAPI: 81 paths / 107 operations. It is a reference snapshot, not a substitute for regenerating the schema when the backend changes. Some response annotations intentionally use generic JSON; inspect the linked handler/feature document for the concrete wrapper.

## 2. Application structure

Provide these areas, with navigation constrained by the authenticated role and scope:

| Area | Purpose |
|---|---|
| Sign in / MFA | Password login, factor/recovery code, throttling, session expiry |
| Overview | Observed backend/runtime state, visible tasks, available agent/profile metadata |
| Tasks | Queue/history, state filter, approvals, details, events and final result |
| Sessions | Conversation selection, history, composer, summaries and context inspection |
| Agents | Agent list, bound profile, basic description, supported create/rebind controls and admin-only lead delegation permissions |
| Profiles | Personal provider connection, runtime status, explicit consent, endpoint settings |
| Organization | Shared purpose/instructions, directory and deployment node metadata |
| Rooms | Organization/group conversations, group membership, bounded proactive policy |
| Organization bridges | Explicit bilateral configuration, outbox and reviewed incoming messages |
| Usage | Recorded attempts and actual token observations; unknown quota/cost stays unknown |
| Diagnostics | Primary-server-owner-only central machine/error view and forwarding setup |
| Security | Own tokens, logout, MFA enrollment/recovery/disable |
| Telegram | Optional/default-off configuration, activation, deliveries and uncertainty decisions |

Use a collapsible navigation layout, a clear active organization/server indicator, accessible forms, readable conversation/history views and tables that work on small screens. Separate loading, empty, denied, unavailable, failed and successful states. Status must have text/icon meaning as well as color. Do not require animation to understand state.

Avoid fake sample metrics, fabricated online badges and success notifications before the server acknowledges a change. An unsupported feature should be omitted from normal navigation or clearly documented as unavailable; it must not have a pretend working toggle.

## 3. Client architecture and request rules

Put all HTTP, authentication, error normalization, request IDs and SSE handling in one client layer. Keep server-derived data separate from local drafts. Key caches by server origin, organization and effective identity; clear private caches and close streams on logout, identity change or server switch.

Use same-origin relative `/v1/...` URLs in production. For a separate development origin, an administrator must explicitly configure the exact UI origin through `UI_ORIGINS`. CORS is off by default, is not authentication and must not be bypassed using `no-cors`. Browser requests use `credentials: 'omit'`; authentication is an explicit `Authorization: Bearer ...` header, not an assumed cookie.

For JSON mutations send `Content-Type: application/json`, exact documented fields and a bounded body. Unknown fields are often rejected. API JSON bodies are limited to40 KiB; individual fields have smaller server-side limits. Do not send guessed `role`, `model`, `owner_id`, tool permissions or shell fields.

Check HTTP status before decoding success data: fetch does not reject merely because the server returned4xx/5xx. Handle204 with no JSON body. Validate the content type and response shape. A proxy/network failure may return non-JSON; show a localized generic error and the available request ID, never raw HTML or a submitted credential.

Keep bearer tokens only in application memory. Do not put passwords, API keys, provider codes, diagnostic credentials, recovery codes, raw API bodies or conversations in localStorage, sessionStorage, browser URL parameters, analytics, console logs or crash reports. Preferences such as chosen language/theme may be stored locally. A page reload can require sign-in again with this contract; persistent browser authentication requires a separately designed backend feature.

Do not automatically retry state-changing requests. For an operation with `Idempotency-Key`, reuse the same key only for a retry of the same exact logical action/body. A genuinely new submission gets a new key. A lost response means the mutation may have committed; inspect server state and use documented idempotency rather than creating duplicates.

## 4. Sign-in, authorization and MFA

### Initial flow

1. `POST /v1/auth/login` with `{ "username": "...", "password": "...", "code": "..." }`; omit `code` when not supplied. The code can be a TOTP or recovery code.
2. Read `{token,info}` and `X-Organization-ID`. `info` contains token id, user_id, scope, expires_at and revoked. Times are Unix seconds. Read `X-Request-ID` for correlation. Do not log this response.
3. Store the token in memory and call `GET /v1/orgs/{org}/auth/me`. It returns `{actor:{user_id,role,scope},organization:{id,name}}`.
4. Fetch `/runtime`, then visible task/session/agent/profile data as permitted. Do not assume successful server sign-in also connected a provider account.
5. On401, stop automatic reconnects, clear private state and return to sign-in. On429, show throttling and wait; do not repeatedly submit passwords. There is no invented refresh-token endpoint.

Role and scope both apply:

| Identity | Typical permitted UI |
|---|---|
| owner + admin scope | Administration and own personal profiles; central diagnostics only for the primary server organization |
| admin + admin scope | Organization administration and own personal profiles; cannot borrow another human's provider credentials or read server-owner diagnostics |
| member + write scope | Supported task/session/message submissions; no administrative approval/configuration |
| reader | Authorized reads; no data/configuration mutations |
| guest | Shared ordinary tasks/sessions only; cannot enumerate profiles/agents or use organization/group collaboration APIs |

Treat this as a navigation guide, not a replacement for server checks. Some controls require ownership or current private-group membership in addition to role/scope. A read-scoped owner token does not gain admin operations through its role alone. Handle403 as access denied, not as empty content or a logged-out provider.

**Sharing semantics:** `shared:false` on an ordinary task/session limits guest visibility; it does not make that record private to one human. Other non-guest organization readers can read ordinary records. Private group tasks have an additional room-membership policy. Do not label ordinary unshared tasks as personal/private-to-me.

### Security screen

- `GET /tokens` lists own token metadata without raw values; `POST /tokens` creates a scoped, bounded-lifetime token and delivers its value once. Scope and expiry cannot exceed the caller's authority under the generic token API.
- `POST /tokens/rotate` replaces the current token and revokes the old one. Replace the in-memory value and reconnect streams explicitly.
- `DELETE /tokens/{id}` revokes a token; another user's token requires administrative authority.
- `POST /auth/logout` revokes the current bearer. Clear client state even if the network reply is lost; do not keep using a possibly revoked token.
- `POST /auth/totp/enroll` with `{password}` returns a secret/URI/expiry for one enrollment. Show a QR or text representation without third-party QR services.
- `POST /auth/totp/confirm` with `{password,code}` returns `{authentication:{token,info},recovery_codes}` and revokes old tokens. Replace the token and show recovery codes once for the owner's deliberate private storage.
- `POST /auth/totp/disable` with `{password,code}` revokes existing tokens; require sign-in again.

Administrative user listing/creation/role editing and account registration do not have a general REST CRUD interface. Do not build those buttons against `serverctl add-user` from the browser.

## 5. Profiles, provider onboarding and agents

`GET /profiles` returns an array of wrappers `{profile,execution_available,unavailable_reason}`. `profile` contains id, owner_user_id, name, kind and subscription_opt_in. Supported kinds are `mock`, `claude_cli`, `codex_cli`, `openai_endpoint`, `acp`. ACP requires the operator-provisioned fixed agent binary and sandbox; see [ACP runtime requirements](acp.md). Null availability is unobserved, not success or failure.

Create a profile with `POST /profiles` and `{name,kind,subscription_opt_in?}`. Administrative authority is required; ownership is assigned by the server. `GET /agents` returns `{id,name,profile_id}` entries. `POST /agents` creates with `{name,profile_id}`. Rebind an agent through the exact rebind operation in the appendix with `{profile_id}`. Existing queued tasks keep captured profile/agent IDs; rebinding affects future work.

Fetch `GET /profiles/{profile}/runtime` for an owned profile. Interpret `requires_sandbox`, `sandbox_available`, `execution_available`, `logged_in`, `subscription`, `status_source`, `unavailable_reason` literally. Runtime configuration eligibility is not a successful model probe. `/runtime` provides API version, pinned CLI versions, observed sandbox availability, provider_tools_mode and max_agents; honor the advertised agent limit.

Provider onboarding for an owned CLI profile:

1. Claude additionally needs explicit `POST /profiles/{profile}/consent` with `{subscription_opt_in:true}`. Default is false.
2. `POST /profiles/{profile}/connections` creates a connection; poll its returned ID with GET on `/connections/{id}`. States are starting, waiting, exchanging, completed, failed, cancelled, expired.
3. Display only structured `auth_url`, `user_code`, expiry and localized state. Open the authorization URL only through an explicit user action. Validate it as an HTTPS URL; never render it as HTML or treat it as a server API base URL.
4. For a code-entry flow, POST `{code}` to `/connections/{id}/code`. Clear the local field after submission. DELETE `/connections/{id}` cancels this onboarding operation.
5. Recheck profile runtime after completion. Connections expire after10 minutes and do not survive restart. Show profile-busy/rate-limit states; do not start overlapping logins.

The actual Linux host must support the required sandbox. The tested Docker Desktop LinuxKit kernel cannot execute the protected CLI path; show `sandbox_unavailable`, never offer an unsandboxed bypass. Real provider login/model responses remain unverified in project acceptance, even though onboarding/runner code and isolated startup tests exist.

No profile/agent rename/delete API or per-task CLI model selector is currently implemented. Profile ownership cannot be changed by sending an extra JSON field.

### Agent route configuration

`GET /agents/{agent}/route` reads the ordered profile chain, selection and bot policy. New agents default to `cost_aware`; agents that existed before migration029 keep `fixed`. An explicit saved route overrides this default. `PUT /agents/{agent}/route` replaces the route with `{ "links": [...], "policy": { "availability": "only_available|always_works", "api_key_opt_in": null|true|false }, "selection": "fixed|least_used|least_busy|cost_aware", "revision": 0 }`. Send the `selection` returned by GET on every replacement; omitting it retains the legacy fixed behavior. `cost_aware` is a bounded estimate based only on explicit profile prices and the agent's measured provider token mix; until both are known it keeps manual link order. It cannot guarantee provider billing cost. `least_used` balances a task across its frozen non-`never` links by provider-attempt count over seven days; ties use link order. `least_busy` waits in the durable queue while every eligible profile has an active execution attempt, then chooses the first idle link; its persisted exponential wake time is capped at 30 seconds and rechecked after restarts. These policies do not report or infer live quota. Each link has `profile_id`, `mode` (`auto`, `ask`, `never`), optional `api_key_opt_in`, optional `hours` (`start`, `end`), and optional `usage` (`{"kind":"at_most","value":80}` or `at_least`). The list is capped at16 links; duplicate profiles, invalid hours and percentages above100 are rejected. First link, when present, must match the agent's bound primary profile. Updates require admin authority and the current revision; stale revisions return409.

The server freezes the selected route into each new task. Before execution, the daemon applies profile availability/login, UTC hour windows, API-key consent and usage filters to the frozen route suffix. Unknown provider usage fails closed for numeric filters; if no alternate candidate qualifies, the task fails instead of being retried forever. Unknown quota alone does not claim headroom and does not prevent an explicitly configured link from being attempted. On a structured quota-exhaustion result, it advances the same task and retains its session/context and idempotency identity. An `ask` link pauses for approval. Generic HTTP429/rate-limit responses do not trigger fallback. The local daemon fixture verifies sequential fallback, per-profile usage, UTC-window skipping and unknown-usage filtering. The F2 gate remains incomplete because quota observers, usage/budget planning and other phase items remain.

## 6. Personal response preferences

The signed-in user can read and update their own typed response-style preferences. These values are suggestions passed to a model as untrusted context; they do not grant roles, tools, profile access, spending authority or execution permissions. Shared automated collaboration does not inherit a human owner's personal preferences. Only ordinary task context snapshots them, so later edits apply to future tasks.

- `GET /v1/orgs/{org}/preferences` returns `{ "user_id": "…", "preferred_language": "auto|sl|en", "response_detail": "auto|brief|balanced|detailed", "revision": 0 }`.
- `PUT /v1/orgs/{org}/preferences` accepts `{ "preferred_language": "sl", "response_detail": "balanced", "expected_revision": 0 }` and returns the saved values with the incremented revision.
- Include the current bearer token and `X-Organization-ID`. A stale revision returns `409`; refresh the preferences before offering a retry. Unknown JSON fields are rejected.
- Localize the controls and their labels in the UI's `sl` and `en` catalogs. Do not treat the language field as a general UI locale switch; it affects suggested response language only.

The server is authoritative for the saved values. Never store a user preference as an instruction or merge it into trusted system policy.

## 7. OpenAI-compatible endpoint settings

Use the owner-only GET/PUT `/profiles/{profile}/endpoint`, not provider OAuth, for `openai_endpoint` profiles. GET can return404 for unconfigured state. The view contains origin, model, source, enabled, api_key_configured, api_key_opt_in and revision; no key is returned.

Example initial disabled configuration:

```json
{
  "origin": "http://127.0.0.1:1234",
  "model": "owner-chosen-model-name",
  "source": "local",
  "enabled": false,
  "api_key_opt_in": false,
  "expected_revision": 0
}
```

Local origins require canonical literal loopback IPs and refer to the **backend container's** network namespace, not the browser's machine. `localhost`, LAN IPs, URL paths/query strings and ambiguous IP aliases are rejected for local source. API-key source requires an HTTPS origin, a key and explicit paid-API opt-in when enabled.

A PUT is a full replacement: missing `api_key` clears the stored key. Use a separate `api_key_configured` indicator; never submit asterisks as a fake preserved key. Explain replacement/clearing before saving and request the actual key again when required. After a successful save, use the returned revision for later updates; handle409 by refetching and preserving the user's draft for review.

Manual tasks and session turns can use configured endpoints. Text output is returned through normal task SSE; the endpoint has no local-tool authority. Automatic room collaboration additionally requires an **enabled local** endpoint plus explicit owner PUT `/agents/{agent}/collaboration-consent` with `{enabled:true}` and independently enabled organization policy. Every endpoint PUT revokes these grants. Agent-specific consent currently has a write endpoint, not a dedicated GET status endpoint; do not infer a persisted enabled checkbox after reload. Ask for fresh explicit consent after editing. Old dispatched tasks cannot be redirected to changed settings. API-key endpoints remain excluded from automatic collaboration.

See [endpoint contract](endpoints.md) for all bounds. Do not offer install/download/GPU controls: those backend features do not yet exist.

## 8. Task queue, approval and SSE

List with `GET /tasks?limit=50&state=queued&before=...`. Response is `{tasks,next_before}`; state is optional, limit1–100 and cursor exclusive. Summaries intentionally omit input/output. States are `awaiting_approval`, `waiting_bus`, `waiting_question`, `queued`, `running`, `completed`, `failed`. A sender waiting on an agent request appears only with `state=waiting_bus`; an owner task awaiting a human button response appears with `state=waiting_question`. A terminal bus result or question answer/expiry emits a `queued` event and resumes the same task. Fetch selected task detail separately.

For a conversation-style task, explicitly select an existing eligible agent and send:

```json
{
  "input": "user content",
  "approval": true,
  "shared": false,
  "execution": {"kind":"agent"},
  "agent_id": "<agent-uuid>"
}
```

Send it to `POST /tasks` with `Idempotency-Key`. Approval defaults true if omitted. Do not imply an unchecked approval box grants additional tools or spending. A known mock profile/agent is the deterministic UI test backend; the execution label alone is not proof of which bound profile will run.

Administrative users can POST `/tasks/{task}/approve` or `/tasks/{task}/reject`. Disable duplicate submissions while awaiting the response and refetch state after conflicts. There is no general task-cancel endpoint; do not equate closing the browser stream with cancelling server work.

Subscribe using authenticated **fetch**, not native EventSource, to `/tasks/{task}/events`. Use `Accept: text/event-stream` and an AbortController for the client connection. On reconnect, send `Last-Event-ID` as the last fully processed nonnegative integer ID. Keep the cursor per server/org/task, never globally.

SSE parser requirements:

1. Decode UTF-8 incrementally, including characters split across network chunks.
2. Parse lines/blank-line event boundaries across chunks; handle CRLF, comments/keepalives, named events and multiple `data:` lines. Join data lines with newline.
3. Treat event IDs as ordered cursors and deduplicate replay. Backend event data is text, not universally JSON. Do not blindly JSON.parse model answers.
4. On `completed` or `failed`, stop the stream and refresh task detail/history/usage. An endpoint currently returns a final non-streaming model completion through this stream; do not fabricate token-by-token generation.
   On `route_window_opened`, render the localized “route window opened; task resumed” status. This event is replayable and is emitted once before `running`; it is not an OS push or out-of-band alert.
5. On an unexpected stream close, inspect task state. If still nonterminal and authentication is valid, reconnect with bounded backoff. On401/403, stop; do not reconnect indefinitely.
6. Abort/unsubscribe on task selection change, route departure, logout and teardown. Bound buffered event size and release readers; do not accumulate unlimited stream history in memory.

The server revalidates token and task/group permissions while polling. A removed group member or revoked token may lose access midstream. Explain that as lost access, not an empty or deleted task.

For organization dashboard views, the optional authenticated `/dashboard/events` SSE stream emits only `dashboard.refresh` with `{}` and polls every two seconds. It carries no event IDs or task data. Treat it as an invalidation signal and refetch the current authorized REST views; reconnect with bounded backoff and no `Last-Event-ID`. The API caps these streams at 64 per process. Widget schemas/templates remain unimplemented pending the role and data-source contract in [Q22](QUESTIONS.md) and the [acceptance matrix](spikes/f4-dashboard-widget-contract.md).

## 9. Sessions and memory

Create with `POST /sessions` and `{title,agent_id?,shared?}`; sharing requires administration. GET `/sessions` currently returns at most100 visible sessions without a collection cursor. GET `/sessions/{session}` returns id, agent_id, title, shared, summary and revision.

GET `/sessions/{session}/messages?before=<positive-id>` returns up to100 records in chronological order for that page. Older pages use the oldest loaded message ID; deduplicate by message id. Records contain id, task_id, role and content.

POST `/sessions/{session}/messages` with `{content,approval?}` plus Idempotency-Key returns a task. Render the pending user turn and follow its task SSE; then refresh authoritative history to avoid duplicate assistant messages. Never submit an invented assistant/system role from the browser.

POST `/sessions/{session}/summary` with `{summary,expected_revision}` updates the summary optimistically. GET session `/context` and task `/tasks/{task}/context` are inspection views. Context is bounded, frozen for a running task and labelled untrusted data. Do not present summary text as privileged instructions or imply an unlimited/perfect memory. Changing an agent/profile does not rewrite historical task provenance.

## 10. Shared organization, directory and rooms

GET/PUT `/charter` reads/updates shared `{purpose,instructions,revision}`; updates use expected_revision. These are organization data presented to agents, not executable commands or overrides of server policy.

GET `/agent-directory` returns `{agents,truncated}`. Descriptions update through the documented agent description operation using `{description,expected_revision}`. Show truncation when reported. The runtime currently advertises a32-agent bound; do not assume unlimited directory context.

Department administration uses GET/POST `/departments`, PUT/DELETE `/departments/{department}`, and PUT `/departments/{department}/members`. POST sends `{name,description}` plus Idempotency-Key. PUT sends `expected_revision`; membership sends `{agents:[UUID...],expected_revision}`. DELETE sends `{expected_revision}` and succeeds only for empty departments. Owners/administrators manage metadata; authenticated readers may list it. Membership does not grant access or affect routing.

Admin users may inspect and manage `/agents/{agent}/delegation`. GET reads the current policy (missing policy is all-off, revision 0). PUT sends `{allow_create,allow_remove,allow_call,max_children,revision}` and returns the incremented revision; `max_children` is at most 8 and must be 0 when creation is disabled. DELETE sends `{revision}` and revokes all three permissions. Explain that create uses the lead's existing profile, remove only deactivates its created children, and call creates a bounded room-scoped request. Children do not inherit these permissions. No chat questions/buttons or result-schema lifecycle UI is provided.

GET `/collaboration/rooms` returns visible organization/group rooms. Create groups with POST `{name,members:[agent UUIDs]}`. PUT `/collaboration/rooms/{room}/members` uses `{members,expected_revision}`. Membership is expressed through agents; current owning humans and administrative policy govern group access. Current membership changes affect access to existing group history/tasks.

Room history is GET `/collaboration/rooms/{room}/messages?before=...&limit=...`. Human POST to that path uses `{content,reply_to?}` plus Idempotency-Key. Never submit author identity or impersonate an agent. Server-generated agent messages include task provenance. Poll visible room history/queue; there is no invented room SSE/WebSocket endpoint.

Show automatic collaboration as a separate explicit switch, initially off. GET/PUT `/collaboration/proactive-policy` uses optimistic revision and these validated ranges: interval60–86400 seconds, min_budget_percent5–100, max_turns1–8, cooldown30–86400 seconds, max_tasks_per_hour1–128. `allow_unknown_subscription_quota` defaults false and is an explicit bounded opt-in, not a measured quota or a spending allowance. Paid-profile consent remains personal; one administrator cannot borrow another human's profile.

An enabled policy is not proof that every agent can execute: runtime/profile authority, consent, cooldown, root turn/hour caps and membership still apply. Do not promise always-on autonomous replies when these checks block work.

## 11. Organization bridges, Telegram and recorded usage

Bridge configuration and manual HTTPS messaging already have APIs, but there is no automatic cross-organization chat/history forwarding or remote command execution. Both sides explicitly configure/approve the bridge and node audience. Incoming messages remain pending local review. Outgoing delivery can become uncertain after a lost reply; show uncertainty and require an explicit retry/reconcile decision. Do not silently resend or mark remote receipt as room publication. Use [organization-bridges.md](organization-bridges.md) and the exact appendix routes/payloads.

Telegram is optional and initially disabled. Its UI must explain allowlisted sender/chat/session mappings, service-token permissions, explicit activation and ambiguous delivery decisions. It must never reveal a stored bot token or claim that a fake transport test verified a real Telegram account. Use [channels.md](channels.md); do not create Discord/Slack settings against absent APIs.

GET `/profiles/{profile}/usage` and `/agents/{agent}/usage` are administrator views of recorded attempts, with cursor pages. Show actual attempt state, timestamps, driver and measurement source. `tokens` may contain observed input/cached_input/output. `quota_percent` remains unknown. `cost_eur` is an estimate only when provider-reported token counts and an explicit administrator-configured rate snapshot exist; otherwise render localized unknown, never0%,100% or€0. Mock/mechanical work is not a real model-token observation. The ledger is not provider billing, live quota or active runtime fallback. Admins configure profile rates at `/profiles/{profile}/pricing`; rates are estimates, EUR per million tokens, revisioned and frozen per attempt.

GET `/usage/planner` returns an administrator-only read-only report across four rolling seven-day windows, capped at64 profiles with a `profiles_truncated` flag. `projected_need_tokens` may contain a simple integer mean of up to three prior complete weekly organization totals; no qualifying measured history returns null. It uses aggregate execution metadata and never task content. Render a configured-budget-headroom suggestion only when the current window is fully measured and remaining configured threshold is greater than the projection. Provider quota remaining, quota percent and EUR cost remain unknown/null; never present the suggestion as an alert or task action. See [token budgets](api.md#token-budgets).

## 12. Central diagnostics and all-machine UI

Implement the [diagnostics contract](diagnostics.md) directly. This area is visible only to the primary installation organization's owner using admin scope.

Show machine identity, source organization, last_received_at, credential expiry/revocation, severity/kind filters, clock-skew flag, event time versus receipt time, task/request IDs, retention and dropped-since-start counters. Defaulting the event view to errors can keep heartbeat traffic from hiding relevant failures. Source metadata is untrusted and must be rendered as text. Validate timestamp ranges before formatting dates; show unknown for an out-of-range source clock.

The collector can **observe** explicitly configured sources. It does not remotely reboot machines, install code, inspect host files or administer source organizations. Configuring a source requires that source's owner and API session; do not send the collector owner's bearer to another server. Do not confuse the diagnostic node UUID with a Docker hostname or organization bridge node binding.

Management flow: obtain source node/org IDs → collector owner issues a dedicated grant → source owner saves a disabled HTTPS target with encrypted credential → explicitly enable → confirm received records and advancing acknowledgement. Changes use expected_revision. Never persist the one-time receiver credential in the browser. A full target PUT requires resupplying it; no GET reveals it.

Service configuration survives normal UI logout; grant expiry/revocation, explicit target disable and removal of the configuring/issuing owner's role still stop authority. `authorization_valid` describes source owner authority, not successful remote delivery. Enabled authorized sources emit heartbeat every30 seconds. A stale machine has not been heard from; do not display a definitive hardware diagnosis.

All participating machines must run the instrumented backend build and be explicitly configured. Docker tests simulate multiple machines; physical hosts, OS logs and arbitrary third-party programs are not automatically monitored. Before process startup, during power loss/SIGKILL/OOM or on unavailable disks, some errors cannot be delivered. Show retention/write-drop information honestly.

Frontend-only JavaScript exception ingestion has no dedicated browser-reporting API yet. Use a local redacted error boundary and request-ID correlation for API failures. Do not embed a machine ingest credential in a browser or post raw browser stacks/conversations to `/v1/diagnostics/ingest`. A future browser-reporting adapter needs its own bounded authenticated backend contract.

## 13. Errors, consistency, privacy and localization

| Result | Client behavior |
|---|---|
|400 invalid_input | Preserve a safe draft, mark invalid fields where known, show localized validation; do not repeat automatically |
|401 unauthorized | Clear authentication/private caches, close streams, sign in again |
|403 forbidden | Explain lack of role/scope/ownership/membership; do not retry as another identity |
|404 not_found | Distinguish unconfigured optional settings from a missing selected record |
|409 conflict/profile_busy | Refetch state/revision or show busy operation; do not overwrite concurrent changes |
|429 rate_limited | Stop the burst, show throttling, apply bounded delay; never brute-force login |
|503 unavailable/stopping | Preserve safe UI state, show the supplied reason/request ID; avoid falsely marking configuration as healthy |
|Network/non-JSON/5xx | Localized generic failure, optional response X-Request-ID, bounded deliberate retry |

Known application errors use `{error:"stable_key"}`; framework/proxy failures are not all that shape. Use the i18n catalogs and a generic fallback for unknown codes. UI-added copy must have sl/en keys. Never display raw thrown objects, request headers, login payloads or HTML responses in an error banner. Do not send server/provider keys directly from the browser to model vendors.

Handle revision conflicts with refetch and review; do not automatically overwrite another user's charter, group, summary, endpoint, policy or target change. Disable accidental duplicate writes while an action is pending. Track selected server/org carefully so late responses cannot update a different organization's screen.

Treat model output, messages, file names and remote metadata as untrusted. Render plain text or safely sanitized Markdown without executing HTML/scripts, commands, tool calls or embedded credentials. Do not auto-run code blocks or auto-open model-supplied URLs. Keep diagnostics and token/challenge pages out of browser/service-worker caches.

## 14. Backend features not yet available

These limitations must remain visible in development planning. Existing foundations do not mean a complete runtime feature:

| Planned feature | Current limitation / UI implication |
|---|---|
| Automatic fallback chains | Admin API stores immutable route snapshots; daemon applies verified login/configuration, UTC-window, consent and fail-closed usage filters, with quota fallback on explicit signals. No UI editor; live provider quota remains unknown |
| Live provider quotas, price/currency accounting and budgets | Token ledger and explicit admin-configured EUR-per-token estimates exist; provider billing truth, quota percentages and hard budget enforcement remain unknown/unfinished |
| Cheapest-model selection, wake ping and cost/task-requirement routing | Cost-aware selection is opt-in and uses configured estimated rates plus measured token mix; it cannot guarantee provider billing cost. UTC window openings emit a replayable task event, not an OS push. No per-task CLI model selection API |
| ACP driver | Stable v1 stdio client, fixed sandboxed operator binary; real binary/model behavior COULD NOT TEST |
| Model installation, downloads, GPU passthrough/power caps | Not implemented; endpoint configuration does not install a model |
| Optional per-bot container orchestration | Not implemented; do not expose Docker socket or claim container lifecycle controls |
| User preference injection, login-expiry alerts, full version management | Not complete; current binaries are pinned and runtime checks expose availability |
| Advanced departments/delegation | Existing agents/rooms do not provide full ownership/delegation bus or structured-result workflows |
| Artifact store, file upload/download, collections, agent question workflow | Admin-only raw binary upload/download exists with a 32 MiB bound and SHA-256 response; task-scoped artifact publish/read tools cap content at 32 KiB and grant access to one exact recipient task. A sender resumes the same task after a terminal bus response; task GET/list expose `waiting_bus`. Admins can configure fixed primitive-field result schemas, assign up to 100 schemas per agent with optimistic revisions, and page collection documents; current limits are 100 schemas, 10,000 documents and 100,000 task submissions per collection. Running tasks can submit a result only when the current executing agent has the schema assigned, using persisted task provenance at submission time; results are atomically upserted by a string natural key and schemas freeze after first use. Lead delegation is admin-granted, default-off, revisioned and audited; create/remove/call permissions are rechecked against live organization/task provenance and bounded to eight children. Human chat supports authenticated bounded boolean or 2–8 choice questions, idempotent answers, expiry, and durable task suspension/restart/resumption on answer. Nested result fields, deletion/retention policy, and complete structured-result workflow remain incomplete.
| Scheduler and signed webhook triggers | Not implemented as a complete user feature |
| Server MCP, scripts/skills/compaction and advanced mechanical triggers | Not complete; existing SHA256/JSON operations are a small bounded subset |
| Weekly usage planner and inefficiency detector | Historical projected need from complete provider-reported weeks and configured-threshold suggestions are available; provider quota and usage-to-progress signals remain unavailable. Near-duplicate, provisional no-progress/ping-pong observations are admin-only and observe-only; graded actions remain unimplemented |
| IMAP/SMTP application | Not implemented |
| Full-server restore/retention/deletion lifecycle | Online organization backup CLI exists; a complete restore/retention/GDPR/admin UI API is not implemented |
| Browser/computer use, Discord/Slack, rich blocks/dashboard agent, Composio | Not implemented |
| mTLS remote-node control | Not implemented; manual HTTPS bridges/diagnostic ingest are separate limited features |
| Task cancel, profile/agent rename/delete, general user administration REST | Not present; only show actual supported operations |
| Browser error-report endpoint, audit-log browser API, arbitrary server metrics | Not present; use central operational diagnostics only as implemented |
| Frontend backend-for-frontend/SSR/cookie sessions | Not supplied by this static UI contract |

Separately, real provider-account login/model replies, actual local weights/GPU, TrueNAS/physical remote host compatibility and live Telegram accounts remain **unverified**, which differs from an absent API. The current local Docker kernel cannot execute the required CLI sandbox. Do not represent these as proven working integrations.

## 15. Implementation order and acceptance

Build in reviewable increments:

1. Static app shell, sl/en catalogs, sign-in/auth-me, client-layer errors and role-aware navigation.
2. A known mock agent, real task submit/list/detail/approval and authenticated SSE; then session history.
3. Profiles/runtime/provider onboarding and endpoint settings with explicit consent and unknown states.
4. Shared charter/directory, rooms/members/policy, current-membership access changes.
5. Usage, central diagnostics and source/collector configuration; bridge/Telegram management only with their documented limits.
6. Responsive/accessibility checks, private-data handling, deployment assets and end-to-end verification.

Minimum UI acceptance tests against an actual disposable backend:

- Sign in, invalid credentials, throttling, MFA/recovery, expiry/logout and token rotation; no credentials in logs/storage/URLs.
- A reader cannot mutate, a guest sees only allowed shared data, an admin cannot borrow another human's profile or open server-owner diagnostics.
- Create a task on a known mock profile, approve/reject as permitted, consume SSE, reconnect with Last-Event-ID and avoid duplicate results.
- Split UTF-8/SSE chunks, multiline data, keepalives, network close and authorization removal midstream.
- Reload visible queue/history/session data after backend restart; no fake optimistic successes.
- Resolve409 revisions without overwriting another editor's changes.
- Show unsupported sandbox, unconfigured/disabled endpoint, profile busy and unknown quotas accurately.
- Endpoint key replacement/clearing is explicit; changing configuration revokes local collaboration consent.
- Private-group membership removal removes room/task access; no cached private content survives identity changes.
- Owner diagnostics filters/cursors and request IDs work; other identities cannot access it. Two explicitly configured source installations appear at the collector; stale/expired/revoked states are honest.
- UI logout leaves the explicitly configured diagnostic service running; explicit disable/revoke stops future authorized delivery.
- Static production build works through the gateway, including a deep-link refresh and narrow viewport/keyboard-only operation.

Existing backend verification commands are `sh scripts/check-core.sh` and mock-allowed `sh scripts/gate-f1.sh`. Distributed fixtures are `scripts/smoke-diagnostics.py` and `scripts/smoke-diagnostics-docker.py`. UI-specific tests must be added with the frontend; a mock-only component demo does not establish an integrated application.

No production deployment, port forwarding, real provider login or account action is authorized merely by this guide. The owner will configure Docker/network exposure. The UI may be supplied gradually; keep the API client and route/state contracts stable so design components can be replaced independently.

## 16. Handoff checklist

Deliver source, lockfile, reproducible static build command, generated public assets, environment-variable names without secrets, exact supported routes, test commands/results and known limits. Include a short list of backend changes truly required by the supplied design; do not quietly fabricate client-only versions of absent server features.

When reporting completion, distinguish tested real backend flows, deterministic mock/HTTP fixtures, visual-only states and unavailable real-account verification. No statement that all functions work is justified by a green frontend build alone.

## References

- [UI/runtime contract](ui-integration.md), [API overview](api.md), [tasks](tasks.md), [structured task results](task-results.md), [endpoints](endpoints.md), [collaboration](collaboration.md), [organization bridges](organization-bridges.md), [usage](usage.md), [diagnostics](diagnostics.md), [progress](PROGRESS.md).
- Local MDN mirror did not include the Fetch/SSE/TextDecoder API pages; the exact browser behavior above was checked against official [Fetch](https://developer.mozilla.org/en-US/docs/Web/API/Fetch_API/Using_Fetch), [SSE](https://developer.mozilla.org/en-US/docs/Web/API/Server-sent_events/Using_server-sent_events) and [TextDecoder](https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder/decode) documentation. Code examples here are protocol payload examples; no complete frontend implementation is claimed tested.

## Appendix A. Exact route inventory from generated OpenAPI

All abbreviated feature paths above are relative to `/v1/orgs/{org}` except where explicitly written as absolute. Paths in this appendix are absolute API paths. Browser application route names are your own UI concern; never collide with reserved `/v1` and `/health`.

| Method | Absolute path | Request schema | Documented success |
|---|---|---|---|
| GET | `/health` | `—` | 200 |
| POST | `/v1/auth/login` | `Login` | 200 |
| POST | `/v1/diagnostics/ingest` | `DiagnosticBatch` | 200 |
| GET | `/v1/orgs/{org}/agent-directory` | `—` | 200 |
| GET | `/v1/orgs/{org}/agents` | `—` | 200 |
| POST | `/v1/orgs/{org}/agents` | `CreateAgent` | 201 |
| GET | `/v1/orgs/{org}/agents/{agent}/route` | `—` | 200 |
| PUT | `/v1/orgs/{org}/agents/{agent}/route` | `AgentRouteConfig` | 200 |
| GET | `/v1/orgs/{org}/agents/{agent}/budget` | `—` | 200 |
| PUT | `/v1/orgs/{org}/agents/{agent}/budget` | `TokenBudgetPolicy` | 200 |
| GET | `/v1/orgs/{org}/agents/{agent}/budget/usage` | `—` | 200 |
| PUT | `/v1/orgs/{org}/agents/{agent}/collaboration-consent` | `AgentConsent` | 204 |
| PUT | `/v1/orgs/{org}/agents/{agent}/description` | `SetDescription` | 200 |
| GET | `/v1/orgs/{org}/agents/{agent}/delegation` | `—` | 200 |
| PUT | `/v1/orgs/{org}/agents/{agent}/delegation` | `SetLeadPermissions` | 200 |
| DELETE | `/v1/orgs/{org}/agents/{agent}/delegation` | `RevokeLeadPermissions` | 204 |
| POST | `/v1/orgs/{org}/agents/{agent}/profile` | `Rebind` | 204 |
| GET | `/v1/orgs/{org}/agents/{agent}/usage` | `—` | 200 |
| POST | `/v1/orgs/{org}/artifacts` | `octet-stream` | 201 |
| GET | `/v1/orgs/{org}/artifacts/{sha256}` | `—` | 200 |
| GET | `/v1/orgs/{org}/inefficiency` | `—` | 200 |
| GET | `/v1/orgs/{org}/usage/planner` | `—` | 200 |
| POST | `/v1/orgs/{org}/auth/login` | `Login` | 200 |
| POST | `/v1/orgs/{org}/auth/logout` | `—` | 204 |
| GET | `/v1/orgs/{org}/auth/me` | `—` | 200 |
| POST | `/v1/orgs/{org}/auth/totp/confirm` | `FactorProof` | 200 |
| POST | `/v1/orgs/{org}/auth/totp/disable` | `FactorProof` | 204 |
| POST | `/v1/orgs/{org}/auth/totp/enroll` | `PasswordProof` | 200 |
| POST | `/v1/orgs/{org}/bridges/grants/{token}/revoke` | `—` | 204 |
| GET | `/v1/orgs/{org}/bridges/inbox` | `—` | 200 |
| POST | `/v1/orgs/{org}/bridges/inbox` | `BridgeEnvelope` | 202 |
| POST | `/v1/orgs/{org}/bridges/inbox/{message}/review` | `Review` | 200 |
| GET | `/v1/orgs/{org}/bridges/outbox` | `—` | 200 |
| POST | `/v1/orgs/{org}/bridges/outbox/{message}/reconcile` | `—` | 200 |
| POST | `/v1/orgs/{org}/bridges/outbox/{message}/retry` | `—` | 200 |
| POST | `/v1/orgs/{org}/bridges/outbox/{message}/send` | `—` | 202 |
| POST | `/v1/orgs/{org}/bridges/{bridge}/grants` | `Grant` | 201 |
| POST | `/v1/orgs/{org}/bridges/{bridge}/outbox` | `Prepare` | 201 |
| PUT | `/v1/orgs/{org}/bridges/{bridge}/target` | `Target` | 204 |
| GET | `/v1/orgs/{org}/budgets/organization` | `—` | 200 |
| PUT | `/v1/orgs/{org}/budgets/organization` | `TokenBudgetPolicy` | 200 |
| GET | `/v1/orgs/{org}/budgets/organization/usage` | `—` | 200 |
| GET | `/v1/orgs/{org}/channels/telegram` | `—` | 200 |
| POST | `/v1/orgs/{org}/channels/telegram` | `CreateTelegram` | 201 |
| GET | `/v1/orgs/{org}/channels/telegram/{channel}` | `—` | 200 |
| GET | `/v1/orgs/{org}/channels/telegram/{channel}/deliveries` | `—` | 200 |
| POST | `/v1/orgs/{org}/channels/telegram/{channel}/deliveries/{delivery}/resolve` | `Resolution` | 204 |
| POST | `/v1/orgs/{org}/channels/telegram/{channel}/enabled` | `Activation` | 204 |
| POST | `/v1/orgs/{org}/channels/telegram/{channel}/service-token` | `ServiceToken` | 204 |
| GET | `/v1/orgs/{org}/charter` | `—` | 200 |
| PUT | `/v1/orgs/{org}/charter` | `SetCharter` | 200 |
| GET | `/v1/orgs/{org}/collaboration/bridges` | `—` | 200 |
| POST | `/v1/orgs/{org}/collaboration/bridges` | `CreateBridge` | 201 |
| PUT | `/v1/orgs/{org}/collaboration/bridges/{bridge}/enabled` | `EnableBridge` | 200 |
| GET | `/v1/orgs/{org}/collaboration/proactive-policy` | `—` | 200 |
| PUT | `/v1/orgs/{org}/collaboration/proactive-policy` | `SetPolicy` | 200 |
| GET | `/v1/orgs/{org}/collaboration/rooms` | `—` | 200 |
| POST | `/v1/orgs/{org}/collaboration/rooms` | `CreateGroup` | 201 |
| PUT | `/v1/orgs/{org}/collaboration/rooms/{room}/members` | `SetMembers` | 200 |
| GET | `/v1/orgs/{org}/collaboration/rooms/{room}/messages` | `—` | 200 |
| POST | `/v1/orgs/{org}/collaboration/rooms/{room}/messages` | `HumanMessage` | 201 |
| GET | `/v1/orgs/{org}/collections/{collection}/records` | Query: `after?`, `limit?` | 200 |
| GET | `/v1/orgs/{org}/diagnostics` | `—` | 200 |
| GET | `/v1/orgs/{org}/diagnostics/grants` | `—` | 200 |
| POST | `/v1/orgs/{org}/diagnostics/grants` | `Grant` | 201 |
| DELETE | `/v1/orgs/{org}/diagnostics/grants/{grant}` | `—` | 204 |
| GET | `/v1/orgs/{org}/diagnostics/target` | `—` | 200 |
| PUT | `/v1/orgs/{org}/diagnostics/target` | `Target` | 200 |
| GET | `/v1/orgs/{org}/node` | `—` | 200 |
| PUT | `/v1/orgs/{org}/node` | `BindNode` | 200 |
| GET | `/v1/orgs/{org}/openapi.json` | `—` | 200 |
| GET | `/v1/orgs/{org}/profiles` | `—` | 200 |
| POST | `/v1/orgs/{org}/profiles` | `CreateProfile` | 201 |
| POST | `/v1/orgs/{org}/profiles/{profile}/connections` | `—` | 201 |
| DELETE | `/v1/orgs/{org}/profiles/{profile}/connections/{connection}` | `—` | 200 |
| GET | `/v1/orgs/{org}/profiles/{profile}/connections/{connection}` | `—` | 200 |
| POST | `/v1/orgs/{org}/profiles/{profile}/connections/{connection}/code` | `SubmitCode` | 200 |
| POST | `/v1/orgs/{org}/profiles/{profile}/consent` | `Consent` | 204 |
| GET | `/v1/orgs/{org}/profiles/{profile}/endpoint` | `—` | 200 |
| PUT | `/v1/orgs/{org}/profiles/{profile}/endpoint` | `ConfigureEndpoint` | 200 |
| GET | `/v1/orgs/{org}/profiles/{profile}/runtime` | `—` | 200 |
| GET | `/v1/orgs/{org}/profiles/{profile}/usage` | `—` | 200 |
| GET | `/v1/orgs/{org}/result-schemas` | `—` | 200 |
| PUT | `/v1/orgs/{org}/result-schemas` | `SetSchema` | 200 |
| GET | `/v1/orgs/{org}/agents/{agent}/result-schemas` | `—` | 200 |
| PUT | `/v1/orgs/{org}/agents/{agent}/result-schemas` | `SetAgentSchemas` | 200 |
| GET | `/v1/orgs/{org}/profiles/{profile}/pricing` | `—` | 200 |
| PUT | `/v1/orgs/{org}/profiles/{profile}/pricing` | `SetProfileTokenPricing` | 200 |
| GET | `/v1/orgs/{org}/runtime` | `—` | 200 |
| GET | `/v1/orgs/{org}/sessions` | `—` | 200 |
| POST | `/v1/orgs/{org}/sessions` | `CreateSession` | 201 |
| GET | `/v1/orgs/{org}/sessions/{session}` | `—` | 200 |
| GET | `/v1/orgs/{org}/sessions/{session}/context` | `—` | 200 |
| GET | `/v1/orgs/{org}/sessions/{session}/messages` | `—` | 200 |
| POST | `/v1/orgs/{org}/sessions/{session}/messages` | `Message` | 201 |
| POST | `/v1/orgs/{org}/sessions/{session}/summary` | `Summary` | 200 |
| GET | `/v1/orgs/{org}/tasks` | `—` | 200 |
| GET | `/v1/orgs/{org}/preferences` | `—` | 200 |
| PUT | `/v1/orgs/{org}/preferences` | `UpdatePreferences` | 200 |
| POST | `/v1/orgs/{org}/tasks` | `CreateTask` | 201 |
| GET | `/v1/orgs/{org}/tasks/{task}` | `—` | 200 |
| POST | `/v1/orgs/{org}/tasks/{task}/approve` | `—` | 204 |
| GET | `/v1/orgs/{org}/tasks/{task}/context` | `—` | 200 |
| GET | `/v1/orgs/{org}/tasks/{task}/events` | `—` | 200 |
| POST | `/v1/orgs/{org}/tasks/{task}/reject` | `—` | 204 |
| GET | `/v1/orgs/{org}/tokens` | `—` | 200 |
| POST | `/v1/orgs/{org}/tokens` | `CreateToken` | 200 |
| POST | `/v1/orgs/{org}/tokens/rotate` | `—` | 200 |
| DELETE | `/v1/orgs/{org}/tokens/{token}` | `—` | 204 |

## Appendix B. Request fields from the same schema

Fields marked `*` are required by the generated schema. Nested enums/DTOs, defaults and narrower validation bounds remain in OpenAPI and the feature documents. Secret fields remain write-only; do not generate debug/logging code that prints these objects.

Collection records are ordered by natural key and use a bounded keyset page (`limit` defaults to 100 and must be 1–100). Pass the last returned `natural_key` as `after` for the next page; it is an exclusive cursor. See [structured task results](task-results.md) for the contract and limitations.

| Schema | Properties (`*` required) |
|---|---|
| `Activation` | `enabled*` |
| `AgentConsent` | `enabled*` |
| `BindNode` | `label*`, `node_id*` |
| `BridgeEnvelope` | `content*`, `created_at*`, `destination_node_id*`, `destination_organization_id*`, `expires_at*`, `message_id*`, `source_node_id*`, `source_organization_id*` |
| `ConfigureEndpoint` | `api_key`, `api_key_opt_in`, `enabled`, `expected_revision*`, `model*`, `origin*`, `source*` |
| `Consent` | `subscription_opt_in*` |
| `CreateAgent` | `name*`, `profile_id*` |
| `AgentRouteConfig` | `links*`, `policy*`, `revision*` |
| `ArtifactUpload` | `sha256*`, `size_bytes*` |
| `CreateBridge` | `capabilities*`, `destination_node_id*`, `destination_organization_id*` |
| `CreateGroup` | `members*`, `name*` |
| `CreateProfile` | `kind*`, `name*`, `subscription_opt_in` |
| `CreateSession` | `agent_id`, `shared`, `title*` |
| `UpdatePreferences` | `expected_revision*`, `preferred_language*`, `response_detail*` |
| `CreateTask` | `agent_id`, `approval`, `deferrable`, `execution`, `input*`, `shared` |
| `CreateTelegram` | `allowed_users*`, `bot_token*`, `chat_id*`, `name*`, `require_approval`, `service_token*`, `session_id*` |
| `CreateToken` | `lifetime_seconds*`, `scope*` |
| `DiagnosticBatch` | `events*`, `id*`, `source_node_id*`, `source_organization_id*` |
| `EnableBridge` | `enabled*`, `expected_revision*` |
| `FactorProof` | `code*`, `password*` |
| `Grant` | `lifetime_seconds*`, `source_node_id*`, `source_organization_id*` |
| `HumanMessage` | `content*`, `reply_to` |
| `InefficiencyReport` | `oversized_inputs_skipped*`, `sample_truncated*`, `sampled_tasks*`, `signals*`, `window_end*`, `window_start*` |
| `InefficiencySignal` | `count*`, `kind*`, `task_ids*` |
| `Login` | `code`, `password*`, `username*` |
| `Message` | `approval`, `content*`, `deferrable` |
| `PasswordProof` | `password*` |
| `Prepare` | `content*`, `ttl_seconds*` |
| `Rebind` | `profile_id*` |
| `Resolution` | `delivered*` |
| `ResultFieldDefinition` | `field_type*`, `name*`, `required*` |
| `ResultSchemaDefinition` | `collection*`, `fields*`, `natural_key_field*` |
| `Review` | `room_id` |
| `ServiceToken` | `service_token*` |
| `SetCharter` | `expected_revision*`, `instructions*`, `purpose*` |
| `SetDescription` | `description*`, `expected_revision*` |
| `SetMembers` | `expected_revision*`, `members*` |
| `SetProfileTokenPricing` | `expected_revision*`, `rates*` |
| `SetPolicy` | `allow_unknown_subscription_quota`, `cooldown_seconds*`, `enabled*`, `expected_revision*`, `interval_seconds*`, `max_tasks_per_hour`, `max_turns*`, `min_budget_percent*` |
| `SetSchema` | `definition*`, `expected_revision*` |
| `TokenBudgetPolicy` | `limit_tokens`, `mode*`, `revision*`, `scope*` |
| `SubmitCode` | `code*` |
| `Summary` | `expected_revision*`, `summary*` |
| `Target` | `ca_pem`, `collector_node_id*`, `credential*`, `enabled`, `expected_revision*`, `origin*` |
