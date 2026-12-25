# 021: What a running agent can use

Status: accepted for implementation, 2026-12-25.

- Skills (agent skill snapshots, assigned catalog items) and assigned Obsidian vaults reach the model, in chat and in background runs. Their content is information, not server instructions.
- Web search is on for every agent by default (owner decision). Page reading is off until an administrator turns it on per agent, because Botbook cannot guarantee that a fetched address is public. No shell and no file writes are added. An administrator can turn the web off per agent.
- Page content is untrusted. A run which may open pages gets no vault text, so a page cannot ask for it. Earlier answers in the same conversation may still quote notes.
- API: `PUT /v1/orgs/{org}/agents/{agent}/effort` also accepts `web: bool`; `GET /v1/orgs/{org}/agents/efforts` also returns `web_off: [agent uuid]`.
- `PUT .../effort` accepts `web_fetch: bool` for page reading; the efforts `GET` returns `web_fetch_on`, the agents which may open pages now.

## Implementation notes

- Skills (up to 32 KiB) and vault excerpts (4 KiB per note, 48 KiB together with skills) travel in the organization context. Only `.md` and `.txt` files are read; hidden entries and links are skipped.
- Claude gets `WebSearch` and `WebFetch` (checked with Claude Code 2.1.358; the image pins 2.1.220). Codex gets `web_search="live"` (checked with 0.146.0). Antigravity arguments are unchanged. Local endpoint and ACP agents have no web tool.
- WebFetch connects from the CLI process: on 2026-12-25 it opened a TLS connection to `127.0.0.1`. It upgrades HTTP to HTTPS and verifies certificates, but private addresses are not refused.
- On k3s Botbook creates the NetworkPolicy of `docs/k8s/cli-sandbox-egress.yaml` before a run with page reading. If it cannot (no RBAC right), the run gets search only. Enforcement depends on the cluster's network plugin and was not tested. Outside k3s the sandbox helper allows outgoing TCP to port 443, private addresses included: turning page reading on there accepts that.

## Protection against injected instructions

- An answer written after using the web (or by Codex with web on, or Antigravity, which report nothing reliable) is outside content for later runs, bus requests and replies; the running task keeps its own rights.
- ACP and Antigravity refuse outside tasks, since their own tools cannot be switched off.
- A task is outside content unless its origin is known: written by a signed-in person, an administrator's schedule, or derived only from such tasks and messages. Mail, webhooks, bridges, chat channels (Telegram and the like), API or MCP tasks not marked as a person's, and every reply or inter-agent request which follows from them are outside content (`crates/store/src/taint.rs`).
- Such a task gets no web, vaults, skills, catalog items or task tools, and no earlier-conversation recall.
- A trusted task never reads outside content: those session exchanges, room messages and recalled exchanges are left out, and a session summary which may hold them is dropped.
- Searches and opened addresses appear in the task's activity; the server log has tool and host only. Codex on k3s reports none.
- Task tools offer no sending or deleting of mail. No outbound mail connector exists. A chat channel still replies to its own chat without an approval step.
