# 021: What a running agent can use

Status: accepted for implementation, 2026-12-25.

- Skills (agent skill snapshots, assigned catalog items) and assigned Obsidian vaults reach the model, in chat and in background runs. Their content is information, not server instructions.
- Web search and page reading are on for every agent by default (owner decision). No shell and no file writes are added. An administrator can turn the web off per agent.
- Page content is untrusted. With vault access this allows data to leave through a crafted address; the per-agent switch is the control.
- API: `PUT /v1/orgs/{org}/agents/{agent}/effort` also accepts `web: bool`; `GET /v1/orgs/{org}/agents/efforts` also returns `web_off: [agent uuid]`.
