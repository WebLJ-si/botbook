# Agent profile routing

## Configuration

Administrators configure an ordered route with `GET` and `PUT /v1/orgs/{org}/agents/{agent}/route`. `AgentRouteConfig` includes up to16 ordered links, bot policy, and an optimistic revision. A configured route must begin with the agent's current bound profile. Empty links mean the bound profile only. Rebinding an agent clears its live route; existing queued tasks keep their own snapshot.

Each link contains a profile ID, mode (`auto`, `ask`, `never`), and optional API-key opt-in, local-hour window, or usage-percent filter. The pure `drivers::router` policy library validates and selects routes for a supplied runtime observation set. The daemon currently applies mode semantics and quota fallback; runtime availability, time-window, and usage-percent filters still need execution integration before the F2 gate is complete.

## Queue and attempt behavior

At enqueue, the store copies the current route config and initial route index into the task in the same transaction as idempotency, session message, context, and audit records. A route edit cannot change a queued task. The task's original agent/profile/session identity does not change during fallback.

Every claim creates an execution-attempt row against the selected profile. Only `Error::QuotaExhausted` advances to the next non-`never` route link. The old attempt is closed as failed, the same task is requeued with its route index advanced, and the next claim rechecks the task creator's access/consent and profile credentials. Session context and the single user message remain unchanged. `ask` pauses the task in `awaiting_approval`; `never` links are skipped. If no eligible route remains, the task fails with the localized `quota_exhausted` key.

Generic HTTP429 responses, login failures, busy profiles, arbitrary error text, and unknown quota do not trigger fallback. OpenAI-compatible endpoints classify only bounded HTTP429 JSON bodies with exact documented codes (`insufficient_quota`, `credit_balance_exhausted`, organization/project usage or spend limit codes) or the documented `error.type=insufficient_quota`. The body is parsed in memory and never logged. Source: [OpenAI Help Center: troubleshooting usage and spend limits](https://help.openai.com/en/articles/6614457-troubleshooting-api-usage-and-spend-limits). Other providers' error shapes are not assumed.

## Verification and gaps

`python3 scripts/smoke-quota-fallback.py` starts a real local daemon plus a loopback fixture: the primary endpoint returns a structured quota code and the backup endpoint completes the same session turn. It checks route snapshot immutability after a config edit, durable task identity, unchanged user/session context, one user message, the fallback event, and attempt usage attributed to each profile. `scripts/check-core.sh` includes this smoke.

No live provider request is made. Claude/Codex quota signals, two real profiles for each vendor, and physical provider/account behavior remain COULD NOT TEST. Runtime availability/hour/usage filters are not yet integrated into daemon selection. See the implementation gate in `docs/implementation-guide.md` and current phase state in `docs/PROGRESS.md`.
