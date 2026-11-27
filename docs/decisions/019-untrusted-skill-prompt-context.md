# Untrusted task-skill prompt context

- Status: implementation slice awaiting required Cargo verification.
- Context: F4 now persists versioned per-agent skills and immutable task snapshots. Tasks need to receive the snapshot without treating it as executable policy or allowing it to alter tool authority.
- Decision: the worker loads skill rows only through the task's immutable snapshot relation and attaches them to `OrganizationContext` immediately before driver invocation. Retries and restarts therefore use the same captured revision; a later library update or deletion does not rewrite an existing task's context.
- Prompt boundary: supported OpenAI-compatible, Claude/Codex CLI, and ACP adapters serialize the context into a structured user turn labeled `kind: untrusted_agent_turn` and `trust: untrusted_data`. The skill list is not added to system/developer messages or tool schemas. No skill text is interpreted or executed by the server.
- Bounds: the serialized skill list may not exceed 32 KiB, in addition to per-field and skill-count limits from the library. Oversize/malformed snapshots fail closed before an external driver call; the server does not silently truncate task instructions.
- Authority: the daemon continues to derive `TaskToolAccess` independently from task state and store checks. Skills cannot grant, revoke or change tools, agents, profiles or authorization.
- Verification plan: synthetic driver fixtures assert the exact untrusted user-data shape and unchanged fixed tool schemas; store tests cover update/delete/reopen stability and over-limit rejection. No live provider behavior is claimed.
- Limits: context compaction, prompt-injection resistance in model behavior, native CLI/ACP structured tool calls, and full F4 acceptance remain outside this slice.
