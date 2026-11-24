# Routing policy foundation

`botbook_drivers::router` is a pure decision library. It consumes a caller-supplied profile snapshot, ordered chain links and the current hour; it never discovers credentials, runs a model or changes task state. It is groundwork for F2, not a completed runtime fallback feature.

Non-API links retain manual order and precede all API-key links. A link can be auto, ask or never. The first eligible ask link returns NeedsApproval and stops consideration; it cannot silently fall through to an executable link. API use requires explicit consent at the bot or link; either explicit false vetoes it. Claude subscription use independently requires the per-profile opt-in.

Unavailable, unlogged-in, exhausted or unknown-quota profiles are skipped with typed reasons. Missing usage is not spare quota. Optional usage thresholds are inclusive; hour windows include the start and exclude the end, including overnight windows. Equal hours mean an empty window. The caller supplies the hour in the intended timezone; no timezone conversion is inferred.

OnlyAvailable defers if no eligible profile exists. AlwaysWorks returns an unavailable decision in that case; the name does not grant API spending or fabricate a working provider. Both modes may use an explicitly permitted API link after non-API links are exhausted.

Eleven deterministic tests cover ordering, quota fallback, consent combinations, ask/never, hour boundaries, missing observations and invalid inputs. Storage, API configuration, live quota observation, cost/task filters, deferred scheduling and execution-time revalidation remain pending. The existing daemon still uses the profile captured at enqueue and fails closed for real CLI profiles.

[Execution observations](usage.md) now preserve provider-reported token counts and per-agent/profile attempt history. These counts do not provide live subscription quota or make the runtime routing policy active.
