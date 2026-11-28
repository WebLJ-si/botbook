# Agent skills

The organization API provides an admin-managed, versioned library of bounded
text skills for each agent. Administrators list and revise a library at
`/v1/orgs/{org}/agents/{agent}/skills`; `PUT /v1/orgs/{org}/agents/{agent}/skills/{key}` creates with
`expected_revision: 0` or updates with the current revision. `DELETE` on that
key requires `expected_revision` as a query parameter. A stale revision returns
409. Skill keys are 1–64 lowercase ASCII letters, digits, `-` or `_`; names are
limited to 128 bytes, descriptions to 512 bytes, and bodies to 16 KiB. Each
agent may have at most 16 skills.

Core-enqueued tasks and the implemented F3 collaboration/bus and current F4
mail-dispatch and scheduled-task creation paths copy the selected agent's
current skill definitions into immutable snapshots inside the task-creation
transaction.
Replaying a task idempotency key does not refresh those snapshots. Later edits
or deletion affect future tasks only. The task creator or an admin can read the captured data at
`GET /v1/orgs/{org}/tasks/{task}/skills`; other task readers cannot use that
route to inspect skill content. The response includes the captured revision and
`trust_boundary: "untrusted_context"`.

Skill text is untrusted model context. The server stores and returns it as data;
it does not parse it as a command, grant tools, change authorization, or execute
it. This slice does not inject skills into provider prompts or implement context
compaction. Any future prompt integration must preserve this trust boundary and
must continue to apply existing task authorization independently of skill text.

This integration branch starts from schema 046, assigns migration 047 to agent
skills, and assigns migration 048 to scheduled agent tasks. This fresh-chain
proposal is not reconciled with all F2/F4/F5 sibling branches or private
persisted databases, so it is not a deployment-compatibility claim. Coordinate
the final migration order and rerun lineage tests before use.
