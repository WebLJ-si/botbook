# 021: What a running agent can use

Status: accepted for implementation, 2026-12-25.

- Skills (agent skill snapshots, assigned catalog items) and assigned Obsidian vaults reach the model, in chat and in background runs. Their content is information, not server instructions.
- Web search and page reading are on for every agent by default (owner decision). No shell and no file writes are added. An administrator can turn the web off per agent.
- Page content is untrusted. With vault access this allows data to leave through a crafted address; the per-agent switch is the control.
- API: `PUT /v1/orgs/{org}/agents/{agent}/effort` also accepts `web: bool`; `GET /v1/orgs/{org}/agents/efforts` also returns `web_off: [agent uuid]`.

## Implementation notes

- Skills (up to 32 KiB) and vault excerpts (4 KiB per note, 48 KiB together with skills) travel in the organization context. Only `.md` and `.txt` files are read; hidden entries and links are skipped.
- Claude gets `WebSearch` and `WebFetch` (checked with Claude Code 2.1.358; the image pins 2.1.220). Codex gets `web_search="live"` (checked with 0.146.0). Antigravity arguments are unchanged. Local endpoint and ACP agents have no web tool.
- WebFetch connects from the CLI process: on 2026-12-25 it opened a TLS connection to `127.0.0.1`. It upgrades HTTP to HTTPS and verifies certificates, but private addresses are not refused. Botbook does not restrict pod egress itself; the operator applies `docs/k8s/cli-sandbox-egress.yaml`. Outside k3s the sandbox helper allows outgoing TCP to port 443 only, private addresses included.
