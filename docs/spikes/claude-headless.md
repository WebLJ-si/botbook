# S1 — Claude headless (PARTIAL)
Question: CLI transport capabilities and profile separation without credential reuse.
Commands: `claude --version`; `claude --help`; `claude auth status --text`; `python3 spikes/cli-profiles/probe.py`.
Observed: 2.1.220; help advertises print, stream-json, resume, MCP config and permission modes. Existing status reports API configuration, not a verified subscription. Both new CLAUDE_CONFIG_DIR profiles, with auth-related environment variables removed, return status exit 1.
Verdict: PARTIAL. Status isolation is observed, but this is not a complete isolation/security proof. The helper never opens credential files or makes model requests.
COULD NOT TEST: real response, session resume, permission round trip, MCP tool execution, statusLine and rate_limits.five_hour/seven_day. Profiles require independent login and guide's network conflict Q5 must be resolved.
Plan effect: Claude subscription opt-in remains off. No real Claude driver enabled.

Offline implementation evidence (2026-11-23): bounded final-result decoder accepts basic documented result/session fields and rejects error/truncated/nonzero-exit fixtures. Current online documentation contains newer CLI features; compatibility with an actual isolated 2.1.220 run is not proven. No provider calls. See decisions/012-cli-output-contract.md.
