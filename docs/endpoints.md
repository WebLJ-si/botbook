# OpenAI-compatible text endpoints

An `openai_endpoint` profile sends chat requests to an explicitly configured server. It is disabled until its human owner enables it. It carries shared organization context and server-owned session history as structured untrusted data in one user message. Responses are text; tools, function calls, partial completions and executable output handling are not supported.

This HTTP client does not launch model code or CLI processes. It does not require the Claude/Codex Linux sandbox. Existing CLI profiles keep their sandbox and independent-login requirements. Installing a model server, selecting model weights, GPU setup and power caps remain separate unfinished work.

## Configure a personal profile

Create the profile through `POST /v1/orgs/{org}/profiles` with `{"name":"local-model","kind":"openai_endpoint"}`. Profile creation requires administrator authority. Configuration belongs to that profile's immutable human owner; another administrator cannot read or change it.

`PUT /v1/orgs/{org}/profiles/{profile}/endpoint` accepts:

```json
{
  "origin": "http://127.0.0.1:1234",
  "model": "my-local-model",
  "source": "local",
  "expected_revision": 0
}
```

`enabled` and `api_key_opt_in` default to false. `api_key` is optional, write-only and encrypted under the application key with organization/profile/owner binding. PUT replaces the full configuration: omitting the key clears it. Configuration reads return `api_key_configured`, never the key. Start with revision0, then supply the returned revision for updates; stale writes conflict.

| Source | Required configuration |
| --- | --- |
| `local` | HTTP or HTTPS with a canonical literal loopback IP, such as `127.0.0.1` or `[::1]`. DNS names, numeric aliases and non-loopback addresses are rejected. A local server may optionally require a bearer key. |
| `api_key` | HTTPS. Enabling requires both a supplied key and explicit `api_key_opt_in:true`. A disabled configuration can be staged without those permissions. |

The origin contains no credentials, custom path, query or fragment. The fixed request path is `/v1/chat/completions`. Model identifiers are bounded strings, never URLs or commands. Local requests address the server's own network namespace: inside Docker, `127.0.0.1` refers to that container. These settings do not provision a host model server or configure Docker access to one.

After reviewing the configuration, the owner explicitly sends `enabled:true` with the current revision and the full settings. Bind an agent to this profile and enqueue an agent task or create a session. Task approval still defaults on. Credentials are not imported from desktop tools, another profile or another organization.

## Runtime and permissions

`GET /profiles/{profile}/endpoint` returns owner-visible configuration metadata. `GET /profiles/{profile}/runtime` reports `requires_sandbox:false` and `status_source:endpoint_configuration`. Its execution flag describes configuration eligibility, not a successful remote health check, authenticated provider account or available quota. The status route makes no model request; login/subscription observations remain null.

Configuration is rechecked before each manual task/session execution. Disabling it prevents subsequent calls. Changes affect later execution attempts, including queued work using that profile. An already issued request can take up to its deadline; daemon shutdown joins the worker before releasing storage. HTTP failures are typed/redacted and do not automatically select another provider or retry. Normal queue recovery remains at-least-once.

Local endpoint profiles can also participate in bounded organization/group collaboration. Configure and enable the local endpoint, then its human owner must explicitly PUT `{"enabled":true}` to `/v1/orgs/{org}/agents/{agent}/collaboration-consent`. The organization proactive policy must independently be enabled. Policy alone never authorizes a local model, including when the policy administrator owns that profile. Local dispatch does not require subscription quota observations; its actual token measurements remain separate from quota/cost.

Every successful endpoint PUT revokes all collaboration grants for that profile, including an identical configuration replacement. Grant again after reviewing the new settings. Queued collaboration captures the endpoint revision; changed settings reject execution/publication even if the owner grants consent again or the daemon restarts. An already issued HTTP request can finish, but its reply is withheld if consent/settings changed. This check does not cancel an in-flight provider request.

API-key sources remain excluded from automatic collaboration, even with API billing opt-in or the unknown-subscription-quota policy enabled. Explicit manual tasks/session turns retain their existing behavior. Enabling an endpoint never grants another human use of the profile.

## Request and observation bounds

The client disables redirects, system proxies, automatic retries and decompression. Connection establishment is bounded to five seconds; the request and response consumption share a sixty-second deadline. Serialized requests are at most 256 KiB, response bodies 1 MiB and final answers 32 KiB. No provider diagnostics, raw error response or credentials are returned in API errors.

The client requests a single non-streaming assistant completion and publishes the final answer through the server's task SSE. Complete, valid provider-reported prompt/cached/completion counts enter the [usage ledger](usage.md). Missing, partial or invalid optional measurements stay unknown; no token, quota or EUR value is invented. Billing consent is separate from Claude subscription consent and does not enable global fallback.

## Verification scope

HTTP fixtures test structured untrusted input, complete usage, optional/malformed usage, errors, tool/partial-response rejection, redirects, proxy isolation and size bounds. Store/API tests cover personal ownership, scope/revocation, encryption, key clearing, revision checks and preservation of the existing usage ledger during migration 014. Migration016 preserves existing dispatch records and revokes legacy endpoint grants, which previously had no automatic execution authority. Tests cover explicit local consent, API exclusion, update/audit rollback and stale-revision rejection after regrant/restart.

`scripts/smoke-endpoints.py` passes an actual daemon→loopback fixture→task/session SSE→usage API flow, including default-off/disabled silence and encrypted-key/session restart. The fixed fixture is not an AI model. Docker verification and its latest executed result are recorded in [progress](PROGRESS.md). Actual model installation, provider account behavior and live model responses remain unverified.

The wire contract follows the official [chat completions API reference](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create); implementation uses the locked reqwest 0.13.5 API.
