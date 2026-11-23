# S2 — Codex headless (PARTIAL)
Commands: `codex --version`; `codex exec --help`; `codex app-server --help`; `codex login status`; `codex app-server generate-json-schema --help`; `python3 spikes/cli-profiles/probe.py`.
Observed: 0.146.0; global status says Logged in using ChatGPT. Both existing, empty CODEX_HOME directories return status exit 1. Both isolated schema generations exit 0. ClientRequest contains rateLimits; ServerRequest contains requestApproval; GetAccountRateLimitsResponse contains rateLimits.
Verdict: PARTIAL. Schemas prove protocol shape, not live account/rateLimits/read responses or working approvals.
COULD NOT TEST: model response, resume, approval/MCP round trip and real rate limits in independently logged-in server profiles. See Q4/Q5.
Plan effect: no copying desktop credentials; real driver must remain unavailable pending integration tests.

Offline implementation evidence (2026-11-23): pinned 0.146.0 event definitions used for bounded single-turn JSONL decoding; synthetic fixtures cover terminal success, partial/tool-output exclusion, token counts and failures. This does not verify an actual subprocess/account, app-server approvals, live quota, MCP or resume. See decisions/012-cli-output-contract.md.
