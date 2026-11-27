# Versioned per-agent skills

- Status: provisional implementation slice; migration number must be coordinated.
- Context: the implementation guide lists skills and context compaction, but the repository has no skill library or task-scoped snapshot/read contract.
- Decision: provide an admin-only per-agent text library with optimistic revisions and strict bounds. Copy the chosen agent's current rows into task snapshot records in the same transaction for core enqueue and current F3 collaboration/bus task creation. Read the immutable snapshot only for the task creator or an admin. Other task-creation integrations need to add this step when stacked.
- Trust boundary: names, descriptions and bodies remain untrusted data. The API labels returned text `untrusted_context`; no content is parsed as instructions, executable commands, tool grants, or server policy. This slice does not put the text into model prompts or claim to implement compaction.
- Replay behavior: a create/update retry with an old expected revision returns conflict without a second write or audit record. Task creation idempotency reuses its original snapshot. Skill deletion affects future task snapshots and preserves prior task records.
- Bounds: at most 16 skills per agent; key 64 bytes; name 128 bytes; description 512 bytes; body 16 KiB.
- Migration: `040-agent-skills.sql` is intentionally provisional. Active F2/F4/F5 sibling branches independently use 040 for runner leases, schedules/mail/webhooks/node certificates/remote desktop/rich blocks. Check final stack order, renumber as needed, and rerun migration tests before deployment.
- Consequences: task authors and administrators can reproduce the version attached to a task; cross-organization IDs and unauthorized current task access fail closed. Provider-specific prompt delivery, compaction, skill discovery by agents, and UI remain unimplemented.
