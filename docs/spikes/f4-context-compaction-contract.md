# F4 context-compaction acceptance and design packet

## Requirement and current behavior

The implementation guide lists context compaction as an F4 automation capability. This branch is based on the latest pushed F4 feature line `origin/codex/f4-observability-metrics` at `25c4c91`; its schema is 46 because of the mailbox and F3 feature stack. This packet does not change that lineage or add a migration.

Current source already bounds context, but it does not compact older turns into a summary:

- `crates/core/src/lib.rs::SessionContext` contains `summary`, recent `messages`, a `revision`, a `frozen` flag, an `UntrustedData` trust marker, and a `truncated` flag.
- `crates/store/src/sessions.rs::bound_context` limits the summary to 8,192 UTF-8 bytes, combined summary and message content to 32,768 bytes, and the recent window to 20 messages. When content exceeds those limits it drops the oldest selected turn or truncates a message at a UTF-8 boundary. It does not preserve omitted details in a generated summary.
- `context_from_db` selects at most 21 recent messages. `capture` freezes the bounded context into `tasks.context_snapshot` on first claim. A later session-summary change does not rewrite an already frozen task snapshot.
- `OrgStore::update_summary` already supports an explicit caller-supplied summary, 8,192-byte validation, optimistic revision checking and an audit event. The authenticated API exposes it as `POST /v1/orgs/{org}/sessions/{session}/summary`; this is manual summary editing, not automatic history compaction.
- `session_messages` remain available through the session history API. No compaction code deletes or rewrites them.

Evidence paths: `crates/core/src/lib.rs`, `crates/store/src/sessions.rs`, `crates/store/migrations/006-sessions.sql`, and `crates/api/src/sessions.rs`.

## What remains undefined

The guide does not define when compaction runs, who can request it, or how a new summary is generated. These choices materially affect token cost, provider credentials, privacy, summary quality and which untrusted data becomes agent context. The existing manual summary endpoint does not resolve those choices.

Q19 records the owner decisions. Until that is resolved, this branch does not add a provider summarization call, an automatic compaction trigger, a new session-summary writer, or a deletion/retention behavior.

## Proposed acceptance after policy is chosen

Any implementation should satisfy all of the following, regardless of the selected generation method:

1. Keep raw session messages immutable and readable under current session authorization. Compaction changes a derived context representation; it is not GDPR deletion or retention cleanup.
2. Preserve the 8,192-byte summary and 32,768-byte total context caps, UTF-8 boundary safety, recent-turn ordering and current 20-message limit unless the owner explicitly changes them.
3. Keep summary text and every included message tagged as `UntrustedData`; compaction must never grant tools, alter route/agent authority, or promote email/web/other-agent content into server instructions.
4. Persist summary provenance (method/version and source revision or message cursor), use optimistic concurrency/idempotency so retries cannot overwrite a newer summary, and audit only bounded metadata rather than conversation content.
5. Freeze a task's context snapshot at the existing first-claim boundary. A compaction after that boundary affects future task contexts only.
6. Cover authorization, role and tenant scope, stale revision, audit rollback, exact budget boundaries, large UTF-8 messages, empty/one-turn sessions, source-history preservation, restart replay, and no mutation of already frozen task snapshots.
7. Add a focused F4 gate and document that provider-generated summaries incur provider cost and remain untrusted. Live provider behavior stays COULD NOT TEST unless explicitly exercised with an authorized isolated profile.

## Future selector names

The design preflight reserves these selectors for a later implementation. They are intentionally absent today:

- Store: `context_compaction_is_bounded_revisioned_audited_and_preserves_raw_history`
- Store: `context_compaction_replay_and_stale_revision_do_not_overwrite_newer_summary`
- Store: `compaction_after_claim_does_not_rewrite_frozen_task_context`
- API: `context_compaction_is_authenticated_bounded_and_org_scoped`
- Daemon: `compacted_context_remains_untrusted_and_has_no_authority_effects`

## Migration and verification status

No migration is proposed. Existing session summary, revision and task snapshot fields are in migration006 and already exist on this schema46 branch. This design packet does not reorder migrations or claim compatibility with any private/deployed database.

`sh scripts/gate-f4-context-compaction-design.sh --check-only` validates the audited source boundary and this design packet without invoking Cargo. Its default mode reports NOT DONE until the reserved implementation selectors exist; it is a design-status preflight, not an implementation gate. No Rust implementation or Cargo verification is included in this packet.
