# Agent skills

The organization API provides an admin-managed, versioned library of bounded
text skills for each agent. Administrators list and revise a library at
`/v1/orgs/{org}/agents/{agent}/skills`; `PUT /v1/orgs/{org}/agents/{agent}/skills/{key}` creates with
`expected_revision: 0` or updates with the current revision. `DELETE` on that
key requires `expected_revision` as a query parameter. A stale revision returns
409. Skill keys are 1–64 lowercase ASCII letters, digits, `-` or `_`; names are
limited to 128 bytes, descriptions to 512 bytes, and bodies to 16 KiB. Each
agent may have at most 16 skills.

Core-enqueued tasks and current F3 collaboration/bus task creation paths copy
the selected agent's current skill definitions into immutable snapshots inside
the task-creation transaction. Replaying a task idempotency key does not refresh
those snapshots. Later edits or deletion affect future tasks only. The task
creator or an admin can read the captured data at
`GET /v1/orgs/{org}/tasks/{task}/skills`; other task readers cannot use that
route to inspect skill content. The response includes the captured revision and
`trust_boundary: "untrusted_context"`.

Skill text is untrusted model context. For each task, the worker loads the
immutable snapshots attached at enqueue time, including after a skill is edited
or deleted and after a task retry/restart. The OpenAI-compatible, Claude/Codex
CLI, and ACP prompt adapters put the snapshots only inside a structured user
turn marked `kind: "untrusted_agent_turn"` and `trust: "untrusted_data"`.
The serialized skill list is limited to 32 KiB; invalid or oversized snapshots
fail closed before provider execution. The skill fields do not enter system or
developer messages or tool schemas. The server does not parse skill content as
commands, grant tools, change authorization, or execute it. Context compaction
is not implemented.

Migration 040 is provisional: current F2/F4/F5 sibling branches use the same
number for runner lease ledgers, schedules, mail, webhooks, node certificates,
remote desktop, and rich message blocks. Final schema numbering and migration
lineage must be coordinated before these branches are stacked or any database
with this provisional schema is treated as deployable.
