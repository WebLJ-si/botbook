# Single-turn CLI output contract

Status: fixture-tested decoder implemented; no process execution or real provider verification.

`botbook_drivers::cli_protocol::Decoder` incrementally accepts complete JSON lines for Claude/Codex. Successful publication requires one recognized terminal success and an actual zero process exit code supplied by the future supervisor. Truncation, malformed records, failed/nonzero exit, mismatched session identity or records after completion invalidate the entire result. Failure is latched; later success cannot overwrite it. Raw provider diagnostics never become public errors.

Codex requires thread.started → turn.started → item events → turn.completed with nonnegative reported token counts. It selects the last completed agent_message, excluding partial text, reasoning and tool output. Token counts are not quota availability or subscription billing. Claude accepts its single JSON result or streamed final result with subtype=success, is_error=false and a matching UUID session ID. Claude usage/quota normalization remains pending.

Limits: 128 KiB per line, 1 MiB transcript and 32 KiB final answer, measured in UTF-8 bytes. The eventual I/O layer must bound reads before line allocation; this pure decoder cannot provide a process output-memory limit by itself. Unknown progress records are bounded and ignored. The contract is deliberately single-turn; background/multi-turn output is not accepted as a completed run.

Sources checked 2026-11-23: installed `claude --help` 2.1.220, `codex exec --help` 0.146.0, [Claude headless output](https://code.claude.com/docs/en/headless), [SDKResultMessage](https://code.claude.com/docs/en/agent-sdk/typescript#sdkresultmessage), and [Codex 0.146.0 event definitions](https://github.com/openai/codex/blob/rust-v0.146.0/codex-rs/exec/src/exec_events.rs). Online Claude docs contain newer features than the installed CLI; only the basic final-result fields are consumed, and real compatibility is unverified. Installed serde_json 1.0.154 source was checked for parsing/value access. No upstream implementation was copied.

Six deterministic tests cover both protocols, ignored tool/partial output, usage, malformed identity/state, failure after partial answer, exit status, trailing events and bounds. These are synthetic fixtures, not captured real CLI sessions. Approval/MCP round trips, subprocess supervision/timeout, sandbox enforcement, isolated login and resume persistence are still required. The daemon continues to reject real CLI tasks; this module grants no execution or credential access.
