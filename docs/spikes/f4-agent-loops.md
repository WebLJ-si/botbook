# F4 bounded agent-loop acceptance

## Guide requirement and current boundary

The implementation guide says repeated task runs should stop at a condition, use the installed CLI for subscription profiles, and use a custom loop only for local models. The supplied guide does not define that condition, who chooses it, where it is evaluated, whether iterations are separate durable tasks or turns in one task, or the iteration/time/cost budget. Q23 records the decisions required before a new loop policy is exposed.

Current limits are narrower and must not be conflated with the requested loop:

| Existing guard | Source | What it bounds | What it does not establish |
|---|---|---|---|
| Eight persisted typed host-tool calls per task | `MAX_TASK_TOOL_CALLS` in `crates/core/src/lib.rs`; enforcement in `crates/store/src/tools.rs` and `crates/daemon/src/lib.rs` | Tool side effects through the durable task-tool journal; interrupted calls replay their recorded result. | Repeated agent runs, CLI invocations, or a condition-based loop. |
| One to eight dispatches for a collaboration root | `ProactiveCollaborationPolicy.max_turns` in `crates/core/src/collaboration.rs`; dispatch enforcement in `crates/store/src/collaboration.rs` | Agent participation/handoffs attached to one room message. | Repeated runs of one agent, or a provider-managed subscription loop. |
| One bounded child CLI execution | `CliRunner` in `crates/drivers/src/cli_runner.rs` | A task prompt execution with a configured timeout capped at600 seconds, process-group cleanup and bounded output. Claude tools/MCP are empty; Codex shell/web/MCP and multi-agent features are disabled. | Multiple subscription calls governed by a loop condition. |

`run_task_tool_loop` in `crates/daemon/src/lib.rs` repeats driver turns only for the typed tool protocol and persisted question/bus continuation. It is not a generic repeated-task loop. Subscription CLI drivers return one completed text answer and do not expose tool callbacks or repeated-task policy. The local-model runner prerequisite is unresolved under F2, so enabling a custom local-model loop would be premature.

## Independent bounded behavior in this slice

The daemon regression `bounded_host_tool_turn_budget_is_durable_and_stops_before_extra_side_effect` exercises the already-defined eight-call tool cap. A scripted owner task repeatedly requests the same bounded artifact operation; the runtime should return `RateLimited` before a ninth operation, keep exactly eight completed journal entries, and add exactly eight artifact audit records. The regression is added but awaits phase-batched Cargo verification. It does not implement the guide's repeated-run loop.

`scripts/gate-f4-agent-loops.sh` selects that regression alongside the existing root-turn bound and CLI tools-disabled regression. It deliberately labels these as partial protections. The F4 aggregate stays NOT DONE until the loop decisions and implementation exist.

## Acceptance requirements once Q23 is resolved

Any future implementation must:

1. Default disabled and bind a loop to one authorized organization, requester, profile, agent, and originating task or room.
2. Treat prompts, skills, model output, and proposed stop conditions as untrusted data; never accept raw shell/argv, SQL, paths, or tool authority from them.
3. Preserve existing profile ownership, subscription consent, route snapshot, task ownership, result/artifact ACL and live revocation checks on every iteration.
4. Persist each iteration intent/result before advancing, make restart and duplicate delivery idempotent, and stop safely on cancellation, revocation, provider failure, approval wait, timeout, or exhausted budget.
5. Bound total iteration count, wall time, prompt/output bytes, tokens when provider-reported, and tool side effects; missing usage remains unknown rather than zero.
6. For subscription profiles, use only a verified supported CLI behavior under its existing isolated profile. Do not emulate a loop with repeated calls until the owner chooses cost, consent, stop-condition, and replay semantics.
7. For local models, wait for an independently approved and verified local runner before adding any custom loop.

No database migration is added in this acceptance slice. No loop activation/configuration API or provider behavior is claimed. The later phase-batched Cargo gate has not run on this branch.
