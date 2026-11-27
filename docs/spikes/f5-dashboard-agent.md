# F5 dashboard-agent architecture and acceptance packet

## Requirement and current boundary

The implementation guide names an optional dashboard agent in F5 (`docs/implementation-guide.md:79`). It does not define its role, inputs, trigger, visibility, output, or authority. The separate F4 requirement calls for a dashboard specification, widget library/templates, and SSE-driven refresh (`docs/implementation-guide.md:75`); that widget/refresh contract is not present on this branch. `docs/ui-build-guide.md` currently lists the dashboard agent as not implemented. This packet does not create a web UI, widget schema, new data permission, API, task, model call, or background worker.

The server exposes existing read paths with different authorization and content scopes:

| Existing source | Source-grounded behavior | Dashboard-agent implication |
|---|---|---|
| `GET /v1/orgs/{org}/tasks` (`crates/api/src/task_list.rs::list`) | Authenticated query goes through the current actor's store; current visibility rules apply, and the API test verifies a guest receives only shared-task metadata. | Any task summary must reuse the same current per-actor filtering; an organization-wide query or a synthesized admin identity must not bypass it. |
| `GET /v1/orgs/{org}/usage/planner` (`crates/api/src/usage.rs::planner`, `crates/store/src/budgets.rs::weekly_usage_planner`) | Store method requires admin; the bounded report uses provider-reported token observations and an explicit organization threshold. | A non-admin task cannot call this merely because an agent is running. The owner must choose a separate approved audience/scope. |
| `GET /v1/orgs/{org}/inefficiency` (`crates/api/src/usage.rs::inefficiency`, `crates/store/src/inefficiency.rs::inefficiency_report`) | Admin-only, bounded recent sample, metadata-only signal counts/IDs; input fingerprints are temporary and task content is not returned. | Preserve these restrictions and the content-free output if the owner authorizes this source. |
| Fixed task tools (`crates/core/src/lib.rs::TaskToolAccess`, `TaskToolCall`, `TaskToolResult`; `crates/daemon/src/lib.rs::run_task_tool_loop`) | A closed typed operation set is checked against current task authority and journaled. It includes collaboration/artifact/result operations, but no dashboard snapshot/read or report-publication operation. | Do not give a dashboard agent an unrestricted API token, raw SQL, arbitrary tool invocation, or new admin/service principal by inference. A future capability must be a typed, bounded, task- and actor-scoped contract. |

The existing usage and inefficiency reports are not an implicit dashboard data grant. A human administrator's permission does not automatically transfer to a model task or service actor. Provider availability, cost, quota, and account consent also cannot be inferred from the guide.

## Architecture options to resolve

These are choices, not implemented behavior:

1. **Invocation:** explicitly requested analysis of a current snapshot; scheduled summary; or continuous/event-driven monitoring. The first minimizes background load, but no option is selected.
2. **Audience and data view:** current requester's visibility; administrator-only organization overview; or a separately defined per-agent grant. These views are not interchangeable.
3. **Output:** ephemeral response in an existing task/session, durable result/document, or a dashboard event. The guide's F4 SSE invalidation asks for zero-token refresh, but does not define how an F5 agent report is delivered or retained.
4. **Authority:** read-only summary/recommendation versus creating tasks, changing configuration, or invoking other agents. No write authority is specified.
5. **Execution identity:** existing user-owned profile routing and consent versus a dedicated operator-approved profile. Do not mint administrator scope or copy credentials to implement the agent.

## Provisional safe reference boundary

Pending Q16, keep the feature disabled and do not add an agent process or tool. If the owner chooses an initial read-only milestone, a reviewable default would be: explicit human invocation; one server-derived actor and organization; a fixed allowlisted projection already visible to that actor; bounded time window, row count and output size; no arbitrary SQL or URL fetch; no write actions; and an untrusted report with source timestamps and clear gaps. Treat this paragraph as a proposal for approval, not as a project decision or authorization grant.

Keep the dashboard agent separate from dashboard/widget rendering. The server may eventually return a typed report, but the owner has not selected a UI, report schema, storage location, refresh mechanism, or retention period. Do not build any frontend as part of this requirement.

## Owner decisions (Q16)

Before implementation, the owner needs to choose:

- **Purpose:** answer a human's dashboard question, produce a scheduled summary, detect changes and alert, or another single bounded use case.
- **Invocation and audience:** who may invoke it; manual, scheduled, or event-driven; and whether output is private to that caller or visible to an organization/room.
- **Exact read scope:** permitted endpoints/tables and fields; whether task/session content is allowed; whether usage, inefficiency, diagnostics, results, and collaboration data are included; row/time/output bounds; and how current role/group visibility is enforced.
- **Effects:** read-only reports/recommendations, or a named set of task/configuration/agent actions. For any writes, identify the human approval and live revocation rules separately.
- **Model/profile and budget:** allowed driver/profile source, explicit profile-owner consent, external provider/data-transfer policy, token/cost budget, and behavior when no eligible profile or quota information exists.
- **Output and lifecycle:** existing API/task destination versus a new server contract, text versus typed rich blocks, whether results are persisted, retention/deletion, audit fields, and what should happen on cancellation, restart, stale input, or model failure.

No answer is inferred from Q12/Q14 or from the F4 dashboard refresh work. The exact F4 widget/SSE contract should be integrated or explicitly coordinated before a dashboard agent depends on it.

## Acceptance matrix after decisions

| Area | Required evidence |
|---|---|
| Default-off | With no explicit enablement, no dashboard-agent task, model request, periodic worker, or external side effect occurs. Missing/invalid configuration fails closed. |
| Caller and tenant identity | Tests cover unauthenticated, wrong organization, reader/member/admin, group-visible/private tasks, role change, token revocation, and caller/task scope changes. No administrator identity is synthesized for a lower-privilege caller. |
| Read model | Every source is named and separately authorized; tenant and row filtering happen before data reaches the model. Tests prove excluded content/fields never enter prompts, logs, reports, or errors. Missing/stale/incomplete observations remain unknown rather than guessed. |
| Bounded execution | Limits cover invocation frequency/concurrency, input rows/time range/bytes, model-call/tool count, wall time, retries, output bytes/blocks, and persisted records. Duplicate requests are idempotent if durable side effects are selected. |
| Write authority | Read-only operation tests prove task/config/agent state is unchanged. If writes are approved, each fixed operation has separate current authorization, human approval as chosen, bounded arguments, audit, idempotency, and revocation tests. |
| Provider handling | Deterministic mock proves context assembly and failures without live credentials. Any live provider behavior is separately recorded as COULD NOT TEST until an owner-approved account/consent is available; no key or raw response enters logs. |
| Output and freshness | Result contract identifies data window/source timestamps and distinguishes unavailable, stale and zero values. Existing rich-block validation is reused only if the owner chooses that format; no renderer/UI is implied. |
| Restart and lifecycle | For any durable scheduling or output, tests cover duplicate trigger, crash/restart, cancellation, stale snapshot, expiry/revocation and cleanup. A model call alone cannot claim exactly-once external effects. |

## Suggested sequence

1. Resolve Q16 and write a short decision record before selecting an actor, trigger, or data scope.
2. Inventory which already-authorized store projections meet that contract; do not add a parallel privileged API for convenience.
3. Define the typed bounded input/output contract and a mock-only acceptance test before connecting a model driver.
4. Implement only the approved invocation and read/write scope, with current authorization checked on every operation and explicit lifecycle/audit behavior.
5. Add a focused gate for the named selectors and keep F5 marked partial until every required extension smoke and the F5 phase gate pass.

## Evidence and status

- Guide: `docs/implementation-guide.md:75,79` distinguishes F4 dashboard/widget/SSE work from the optional F5 dashboard agent.
- UI handoff: `docs/ui-build-guide.md` says dashboard agent/widget features are not implemented; this packet adds no UI.
- Code paths: API/store/task-tool sources listed above show existing role differences, bounded projections, and the absence of a dashboard-specific tool.
- Status: `docs/PROGRESS.md` keeps F4 dashboard/widget schemas and F5 dashboard agent NOT DONE; `scripts/gate-f5.sh` is absent on this branch. Existing focused F5 rich-block gates do not exercise a dashboard agent.

On the final documentation tree, `cargo fmt --all -- --check`, workspace Clippy with `-D warnings`, `cargo test --workspace` (all 137 store tests and all workspace/doc suites), and `cargo deny check` passed; cargo-deny emitted the existing duplicate-crate and unmatched-license warnings. The inherited rich-block contract gate and Slack serializer gate passed, as did `scripts/gate-f3.sh` (exit 0 with process smokes). `git diff --check` and source/Q16 cross-reference scans passed. Verification reused `/private/tmp/botbook-f4-agent-trigger-requests/target`, one Cargo job and incremental compilation disabled; disk stayed at least 6.0 GiB free, above the 5 GiB floor. The temporary worktree-local target symlink was removed. No task data, model/provider, UI, network, credential, browser, Docker, or migration was used. These checks validate the current workspace and inherited F3/rich-block slices only; this packet is not an implementation or F5 phase gate.
