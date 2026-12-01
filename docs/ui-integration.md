# UI integration contract

The image bundles the backend, constrained Claude/Codex CLI runners and a static-file gateway. Supply your own compiled UI under DATA_DIR/ui. No application frontend is generated. The default gateway serves HTTP on container port 8090; Compose publishes it only on the host loopback interface. Use a trusted TLS reverse proxy for remote access. The internal API remains on container loopback port 8080.

## Install and sign in

Build the image, run `docker compose run --rm --no-deps botbook serverctl wizard sl` once to create the organization/owner, then `docker compose up -d`. The wizard delivers the initial token once; normal UI login uses the owner username/password. UI files must contain public assets only, with no symlinks into other DATA_DIR state. Without `/data/ui/index.html` the gateway serves the web UI built into the daemon. For separate machines see organization-deployment.md.

1. Send `POST /v1/auth/login`, JSON `{username,password,code?}`. The optional code is the owner's TOTP/recovery code. The response contains `{token,info}` and `X-Organization-ID`; Cache-Control is no-store. Invalid credentials return 401 and throttling returns 429.
2. Keep the bearer token in client memory and fetch `GET /v1/orgs/{organization}/auth/me` with Authorization. The response contains actor user_id/role/scope and organization id/name. Role and effective scope both constrain UI actions. Token refresh is explicit rotation/login; do not assume a browser cookie.
3. Read `GET /v1/orgs/{organization}/runtime` for observed sandbox availability and required vendor versions. Then list/create profiles and agents. CLI profile list readiness is null until explicitly checked; `GET /profiles/{profile}/runtime` reports connection/subscription/execution status for that profile's owner.
4. To use Claude, the profile owner first posts `{subscription_opt_in:true}` to `/profiles/{profile}/consent`. Consent defaults false. Each paid profile has one immutable human owner; even another administrator cannot use that person's profile or initiate its login. Mock remains a shared local test backend.
5. Start `POST /profiles/{profile}/connections`. Poll `GET /profiles/{profile}/connections/{id}` and show only auth_url/user_code from the structured response. Open the supplied authorization URL in the user's browser. Codex uses device authorization. Claude uses its documented manual-code flow; post `{code:...}` to `/connections/{id}/code` when requested. Codes are write-only input; never log responses or place them in analytics. DELETE the connection URL cancels it.
6. A connection expires after ten minutes and does not survive server restart. At most two logins run globally and one operation owns a profile at a time. After completion query profile runtime again; a completed browser flow alone does not prove an eligible subscription. Existing authentication is preserved rather than overwritten by another login attempt.
7. Create/rebind an agent to the connected personal profile, create a session, and post a message. Tasks default to requiring admin approval; approve or reject using the task API. Read the task SSE stream using fetch so Authorization and Last-Event-ID can be supplied. Native EventSource does not support this bearer-header contract. A queued task waits when its profile is busy connecting; it does not overlap login and execution.

All paths following step 2 are under `/v1/orgs/{organization}`. Login, MFA and challenge responses must not be cached or logged. Logout/revocation and expired credentials close access, including subsequent SSE polls. Machine/organization IDs are metadata; they are never bearer credentials.

## Cross-origin clients

Same-origin UI/API through the gateway needs no CORS configuration. For a separately hosted UI set UI_ORIGINS to a comma-separated list of exact canonical origins, for example `https://ui.example.com,http://localhost:5173`. The default is no cross-origin access. Wildcards, null origins, credentials, paths, query strings and fragments are rejected. Send explicit Authorization with browser credentials omitted. The response exposes X-Organization-ID and X-Request-ID. CORS does not authenticate callers.

## Runtime requirements and actual verification

Real CLI execution requires unprivileged Linux with enabled Landlock ABI6 (kernel 6.12+), compatible seccomp, pinned vendor versions and an independently logged-in profile. There is no unsandboxed fallback. Docker Desktop's tested LinuxKit build has CONFIG_SECURITY_LANDLOCK unset; its API/UI/mock flow works, while real CLI execution correctly reports sandbox_unavailable. This is an observed host limitation, not proof that actual provider execution works elsewhere.

Claude runs with tools disabled. Codex disables shell/web/configured MCP and retains its built-in patch/image tools under a mandatory read-only inner sandbox plus the outer sandbox. No arbitrary-tool/MCP approval round trip or real provider response is claimed. TCP is restricted to destination port 443, with UDP/DNS still available; this is not a provider-only network allowlist. See crates/sandbox/README.md and decisions/012-cli-output-contract.md.

Verification includes password/MFA/token/role tests, real bounded subprocess fixtures, scoped provider login fixtures, default-off CORS, same-origin gateway login→me→mock task→SSE, restart durability and supervisor cleanup. `scripts/smoke-isolated-clis.py --require-enforcement` checks actual isolation and logged-out vendor startup on a supported Linux host without any model request. Real account login/model behavior remains COULD NOT TEST until a user logs into an isolated profile. This contract does not mean all later collaboration/automation phases are complete.

Native Linux CI45443705905 passes that enforcement probe and both pinned Claude/Codex version/logged-out status checks. The tested local Docker Desktop kernel remains unsupported for real execution. Run the strict smoke on the actual destination server before connecting a paid profile.

For an `openai_endpoint` profile, use the [owner-only endpoint configuration API](endpoints.md) instead of CLI OAuth. Its runtime view has requires_sandbox=false and status_source=endpoint_configuration: it reports whether configuration permits an attempt, not remote health, login or quota. Local origins refer to the server's own loopback namespace; API-key sources require HTTPS and explicit paid-API opt-in. HTTP responses carry text only and cannot request local tools. ACP profiles require the fixed operator-provisioned sandboxed agent; runtime status fails closed if that binary is absent. See [ACP runtime requirements](acp.md).

To add a local endpoint agent to automatic organization/group discussions, enable its endpoint configuration and explicitly PUT `{enabled:true}` to `/agents/{agent}/collaboration-consent` as the profile owner. Organization proactive policy is a separate switch. Any endpoint PUT revokes these grants, so the UI must request fresh consent after editing settings. Old dispatched tasks cannot use the new endpoint revision. API-key endpoints remain excluded from automatic discussions.

After login/reconnect, list visible jobs with `GET /v1/orgs/{organization}/tasks?limit=50`, optionally filtering state and paging with the returned next_before cursor. Summaries contain no prompt/answer text. Read task details/SSE when selected; current private-group membership still applies. See [queue/history discovery](tasks.md).

## Owner diagnostics view

The backend now supports the owner's supplied diagnostics UI: machine identities/last-seen, paginated errors filtered by node/kind/severity, request-ID correlation, forwarding status and owner-only collector grant/target setup. Read the [diagnostics UI contract](diagnostics.md#owner-ui-contract), use both i18n catalogs and keep responses/credentials out of analytics and browser storage. Poll the API for updates; a stale heartbeat indicates missing contact, not a proven hardware diagnosis. No frontend has been generated.

Docker and optional host-side HTTPS configuration are described in [diagnostics](diagnostics.md#docker-ui-and-external-access). Existing Compose gateway publishing remains loopback-only; no public ports, router rules or real deployment were changed.
