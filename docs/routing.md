# Agent profile routing

## Configuration

Administrators configure an ordered route with `GET` and `PUT /v1/orgs/{org}/agents/{agent}/route`. `AgentRouteConfig` includes up to16 ordered links, bot policy, and an optimistic revision. A configured route must begin with the agent's current bound profile. Empty links mean the bound profile only. Rebinding an agent clears its live route; existing queued tasks keep their own snapshot.

Each link contains a profile ID, mode (`auto`, `ask`, `never`), and optional API-key opt-in, local-hour window, or usage-percent filter. The pure `drivers::router` policy library validates and selects routes for a supplied runtime observation set. Before an AI task runs, the daemon evaluates the remaining frozen route suffix. Mock and enabled local endpoints are treated as available only from their local configuration; CLI availability/login/subscription comes from the pinned isolated CLI status check and required sandbox. Hour windows use UTC. `ask` selections pause for approval; `never` links are skipped. `only_available` defers when no candidate is available, while `always_works` records an unavailable failure when none qualifies.

An endpoint backed by an API key requires its own endpoint opt-in and `true` bot-level and link-level route consent. The store rechecks that consent in the same transaction that decrypts the credential, so a configuration change between route selection and driver construction cannot bypass the route policy.

## Queue and attempt behavior

At enqueue, the store copies the current route config and initial route index into the task in the same transaction as idempotency, session message, context, and audit records. A route edit cannot change a queued task. The task's original agent/profile/session identity does not change during fallback.

Every claim creates an execution-attempt row against the selected profile. Policy-ineligible candidates are closed as deferred and the same task advances to the next eligible link. Only `Error::QuotaExhausted` records an exhausted attempt and advances on that signal; the next claim reevaluates the frozen suffix. Session context and the single user message remain unchanged. `ask` pauses the task in `awaiting_approval`. If no candidate qualifies under `only_available`, the daemon defers only when a later observation could change the result (such as login or a time window). A missing/disabled endpoint, unavailable sandbox, frozen consent failure, or unknown usage percentage fails with `driver_unavailable` instead of pinning the session indefinitely.

Generic HTTP429 responses, login failures, busy profiles, arbitrary error text, and unknown quota do not trigger quota fallback. A configured link with unknown quota may still be attempted when it has no numeric usage filter; this does not claim that quota is available. Numeric usage filters fail closed when no actual percentage observation exists. Execution token counts are never converted into subscription percentages. OpenAI-compatible endpoints classify only bounded HTTP429 JSON bodies with exact documented codes (`insufficient_quota`, `credit_balance_exhausted`, organization/project usage or spend limit codes) or the documented `error.type=insufficient_quota`. The body is parsed in memory and never logged. Source: [OpenAI Help Center: troubleshooting usage and spend limits](https://help.openai.com/en/articles/6614457-troubleshooting-api-usage-and-spend-limits). Other providers' error shapes are not assumed.

## Verification and gaps

`python3 scripts/smoke-quota-fallback.py` starts a real local daemon plus a loopback fixture: it verifies structured quota fallback and then proves that an empty UTC window skips a candidate and unknown usage does not satisfy an `at_most` filter. It checks route snapshot immutability after a config edit, durable task identity, unchanged user/session context, one user message, route events, and attempt usage attributed to each profile. `scripts/check-core.sh` includes this smoke.

No live provider request is made. Claude/Codex quota percentages/signals, two authenticated profiles for each vendor, and physical provider/account behavior remain COULD NOT TEST. Deferrable least-used scheduling, ACP, local installation/GPU limits, budgets, and the remaining F2 acceptance work are not implemented. See the implementation gate in `docs/implementation-guide.md` and current phase state in `docs/PROGRESS.md`.
