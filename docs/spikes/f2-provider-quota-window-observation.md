# F2 provider quota-window observation (proposal only)

Status: NOT IMPLEMENTED / COULD NOT TEST. This note separates a quota-window reset observation from the requested proactive login-expiry alert. No collector, parser, persistence, API, routing decision, or notification is added by this spike.

## Documented provider signals

The current Codex App Server documentation describes `account/rateLimits/read` and `account/rateLimits/updated`. Its rate-limit response can contain `primary` and `secondary` windows, optional buckets keyed by limit ID, `usedPercent`, `windowDurationMins`, and `resetsAt` as a Unix timestamp in seconds. This is a quota-window observation, not an authentication-expiry field. The official page also distinguishes authentication modes and says rate-limit reads require service-backed authentication; API-key-only and Bedrock authentication do not provide this signal: <https://learn.chatgpt.com/docs/app-server>.

Current Claude Code status-line documentation describes `rate_limits.five_hour` and `rate_limits.seven_day` usage percentages and `resets_at` Unix timestamps. These values are session telemetry, may be absent until the session has received a provider response, and are not documented as token or login expiry. Some newer spend-limit fields are version-gated. The status-line command runs locally for a Claude Code session; Botbook has no collector for it: <https://code.claude.com/docs/en/statusline>.

## Repository evidence and limits

- `docs/PROGRESS.md` records pinned Claude Code 2.1.220 and Codex 0.146.0 startup verification, but only logged-out startup was exercised. The Codex 0.146.0 generated protocol schema contains rate-limit response types; no authenticated profile-scoped `account/rateLimits/read` response was captured. Claude 2.1.220 status-line rate-limit capture is also unverified.
- The official documentation is current provider guidance, not proof that the pinned versions emit these exact fields or that an isolated Botbook profile can collect them safely.
- Existing CLI status checks report login state. Neither the inspected Codex login-status contract nor the documented Claude status-line contract exposes a proactive login-expiry timestamp. Do not derive login expiry from a quota reset, a missing quota value, generic CLI status, token TTL guesses, or an unrelated error.
- A provider reset timestamp does not itself authorize route fallback. Routing must continue to use the existing explicit typed quota/error signals and must treat unknown or stale observations as unknown.

## Candidate observation contract

If a future owner-approved collector is implemented, keep this as a separate profile-scoped observation, not as `UsageAttempt.quota_percent` or a login-expiry field. A minimal record could contain provider, profile ID, source version, observation time, and zero or more bounded quota buckets. Each bucket should have a stable provider bucket identifier, optional used percentage, optional reset timestamp, and optional window duration. Missing fields remain `None`; no value is synthesized. Mark observations stale after a configured age and report stale/absent data as unknown.

The parser should accept only documented field shapes, cap input bytes and bucket counts before materializing records, reject duplicate/unknown fields where practical, and never persist raw status-line JSON or credentials. A collector must use the already isolated profile and supported provider interface; it must not read credential files or call private provider endpoints. An observation alone must not launch or reroute a task.

## Smallest safe future sequence

1. Add fixture-only parsers for the documented Codex response and Claude status-line structures, preserving missing and stale values as unknown. Run focused tests and the full required workspace checks before committing.
2. On separately authorized, isolated provider profiles, verify actual output from the pinned CLI versions without exposing tokens. If the pinned version lacks the documented fields, keep that provider unsupported until upgraded or a supported signal exists.
3. Only after that evidence, design a profile-scoped collector, bounded persistence/API, freshness policy, and owner notification semantics. Keep quota-window reset notices distinct from login-expiry alerts.

Until those steps are complete, quota reset data and proactive login-expiry remain COULD NOT TEST; local-model installation/GPU enforcement and the optional sibling runner remain independently NOT DONE. This proposal does not change F2 acceptance or provide runtime readiness.
