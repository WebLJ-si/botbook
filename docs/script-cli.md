# Script CLI

`serverctl tasks` and `serverctl task-events` provide bounded, non-interactive
read access for local scripts. They use the primary organization configured for
the daemon and accept the caller's existing read-scoped token on standard input.
The token is never included in command arguments or output.

```sh
serverctl tasks --state queued --limit 25 < /secure/path/read-token
serverctl task-events 00000000-0000-4000-8000-000000000000 --after 0 \
  < /secure/path/read-token
```

Both commands emit one JSON document to stdout. `tasks` returns only metadata
summaries and a `next_before` cursor; it does not return task prompts or outputs.
The default page size is 50, and callers may select at most 100 rows. Use
`--before` with the returned sequence cursor to fetch the next page. State names
are the fixed API values: `awaiting_approval`, `waiting_bus`, `waiting_question`,
`queued`, `running`, `completed`, and `failed`.

`task-events` returns at most 100 events after the nonnegative `--after` ID and
includes `next_after` for polling. It caps each event's data at 16 KiB on a UTF-8
boundary and reports both per-event and batch `data_truncated` flags. Since the
cursor advances past a truncated event, clients that require complete large
payloads should use the existing authenticated API stream instead. Event data
may contain untrusted content; scripts must treat it as data and must not execute
it. Invalid options, bad IDs, authentication failures, and authorization
failures exit nonzero.

This local helper does not start a server, execute task content, or add a remote
listener. It does not replace the API's per-request authorization model for
remote clients.

## Read-only local MCP stdio server (`serverctl mcp-stdio`)

`serverctl mcp-stdio [--org <org-id>] [--token-stdin]` runs a default-off,
read-only MCP server over newline-delimited JSON-RPC 2.0 on stdin/stdout for
local tools such as Claude Code and Codex. It authenticates using either
`BOTBOOK_MCP_TOKEN` or `--token-stdin` (first stdin line, never as a CLI
argument) and exposes only `list_tasks` and `list_task_events` using the same
bounded metadata/event limits and visibility checks above. Write MCP tools and
remote HTTP MCP transport remain unimplemented.
