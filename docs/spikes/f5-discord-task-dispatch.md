# F5 Discord command-to-task dispatch design

Status: design plus a verified pure core policy slice; command dispatch remains unimplemented. The verified Discord
ingress still accepts signed PING (`type: 1`) and returns PONG. The policy
contract below does not parse application commands, resolve a Botbook principal,
persist a binding, create tasks, or call Discord. Do not treat this packet as
implemented endpoint behavior.

## Pure policy contract drafted

`crates/core/src/discord_policy.rs` defines canonical nonzero decimal
`DiscordSnowflake` values, a default-disabled `DiscordTaskPolicy`, and explicit
application+guild+channel bindings. All channels in one application/guild
configuration must target the same Botbook organization; each channel has a
fixed room/agent and an explicit Discord-member allowlist. Limits are 64
channel bindings and 128 allowed members per channel. The authorization input
contains IDs only, rejects DM/missing or unbound context, and has no prompt
text, Botbook user/principal, token, or Discord interaction token. Its result
contains only the fixed organization/room/agent, external Discord member ID,
and the closed `ApprovalRequired` admission value (there is no auto-execute
variant). The seven focused Rust tests, fmt, workspace Clippy, workspace tests,
cargo-deny and the policy gate passed. The inherited `scripts/gate-f3.sh` passed on the final tree, including
`check-core`, workspace build and process smokes. It reused the authorized warm
target cache and a temporary worktree `target` symlink for the smoke scripts;
the symlink was verified and removed. The temporary profile overrides matched
the already-verified low-debug cache and kept free space above the 5 GiB floor.

This is a pure policy/data contract, not authorization for configuring it:
`DiscordTaskPolicy::configured` must only receive bindings from a future
owner/admin-authorized source. The core policy does not persist revisions,
revocation, account links, or interaction IDs and cannot protect a remapping
across process restarts. The adapter must still verify the Discord signature
and strict command schema before constructing `DiscordCommandContext`, and the
store/API must revalidate current binding and any attenuated service actor on
every task-creation operation.

## Repository evidence

- `crates/api/src/discord_interactions.rs::receive` verifies the signature
  over timestamp bytes plus exact raw body before JSON parsing, is default-off,
  bounds bodies to 64 KiB, and only recognizes PING. `ApiState` has no Discord
  organization, binding, actor, or replay ledger.
- `crates/api/src/lib.rs::create_task` authenticates a Botbook bearer token
  against a path-supplied organization and accepts input, `agent_id`, execution,
  `shared`, approval, and deferrable controls. Passing Discord fields directly
  to this DTO would let the caller choose authority/configuration the binding
  should own. A future Discord adapter must use a narrow fixed operation, not
  forward an HTTP request or construct a caller-controlled general `CreateTask`.
- `crates/store/src/lib.rs::OrgStore::enqueue_request_with_deferrable` validates
  the current actor in its transaction, snapshots routes, applies profile-use
  authorization, creates an idempotent task keyed by `(created_by,
  idempotency_key)`, and writes `task.created` audit. It bounds task input to
  32,768 bytes. Existing task idempotency rejects reuse with changed task
  parameters.
- `crates/store/src/telegram.rs::OrgStore::telegram_actor` is the closest
  channel-authority precedent: a channel has a fixed session and allowlisted
  Telegram sender IDs; runtime checks enabled state, a stored token ID, current
  expiry/revocation, and a member/write service-user role. Raw API tokens are
  not an HTTP authentication method for this internal channel path.
  `crates/store/src/telegram_delivery.rs::OrgStore::ingest_telegram` checks the
  configured chat and sender, creates a task with a stable update-derived key,
  then records the inbox row and audit. A Discord implementation should retain
  this revalidation model but close the task/inbox split transactionally or
  prove recovery with one stable task idempotency key and a replay-conflict
  record.
- `docs/decisions/010-channel-service-authority.md` requires optional channels
  to default off, bind one channel/session and explicit platform users, and use
  attenuated member/write authority. The F5 guide names optional Discord but
  does not choose organization mapping, Discord-to-Botbook identity linking,
  approval policy, commands, or result delivery.

The new pure policy now encodes only the initial least-privilege context
resolution: default disabled, no DMs, exact app/guild/channel mapping, one org
per guild, allowlisted Discord member, fixed room/agent target, no Botbook
account impersonation, and approval-required admission. It does not implement
channel enablement persistence, admin-consent enforcement, current service
token checks, durable replay, HTTP command decoding, or task creation.

## Recommended least-privilege first command

Support only one explicitly registered guild slash command, initially `/task`
with one bounded text option. Do not accept free-form message events, DMs,
attachments, command names, `org_id`, room/session/profile/agent IDs, task
execution mode, sharing, approval, or deferrable flags from the request. The
server chooses all execution fields from an admin-configured binding. Treat the
submitted text strictly as untrusted task input, never as server instructions.

Use a revisioned, disabled-by-default binding configured by a Botbook owner or
admin after explicit consent. Bind exact Discord `application_id` + `guild_id`
to exactly one Botbook organization, and exact `channel_id` to one configured
room and one fixed agent (or fixed session/agent pair). Reject DMs and any
missing, ambiguous, disabled, stale, or revoked binding. Do not accept an org
selector in the interaction. Prevent a guild binding from silently moving to a
different organization: retain its revocation/replay tombstone or require a
globally unique interaction ledger before reuse.

For the first release, use a dedicated Botbook **member/write** channel service
identity and an explicit allowlist of Discord user snowflakes, following the
existing Telegram channel pattern. Do not use an owner/admin token, mint or
accept a Botbook bearer token from Discord, or derive Botbook roles from
Discord guild roles/permission bitfields. Bind every allowlisted sender to the
fixed operation and target only; require task approval by default. Audit the
local service actor and external Discord sender ID as distinct fields so the
task is attributable without pretending they are the same identity. Unknown
senders and non-member/admin external role claims are denied. An alternative is
an explicit account-link flow mapping Discord users to Botbook members; it
requires a reviewed proof-of-control and unlink/revocation lifecycle that the
repository does not currently implement. Do not introduce that flow implicitly.

## Tenant, idempotency, and authorization sequence

1. Keep the existing default-off key and exact raw-body verification. Parse a
   strict bounded application-command envelope only after signature
   verification. Require application ID, guild, channel, interaction ID,
   sender ID and exact command registration to match the binding; use
   snowflakes as decimal strings, not floating-point JSON numbers. Reject
   unsupported interaction/context types and extra command options.
2. Resolve one current binding from trusted configuration, then open only its
   organization database. In that database transaction recheck binding enabled
   state/revision, fixed room/agent/session, sender allowlist, service-user
   role, write scope, and current token expiry/revocation. Re-resolve target
   agent/profile ownership and current profile-use authorization. Never trust a
   role, guild membership, app permission, target ID, or org ID supplied by the
   caller as Botbook authority.
3. Claim `(application_id, interaction_id)` with a SHA-256 digest of the
   canonical bounded request and a stable binding revision. The first claim
   creates one task and an audit record atomically. An exact retry returns the
   same task/accepted result; reuse of an interaction ID with a different
   digest is a fixed conflict and creates no second task. A retry after binding
   revocation/revision change must fail closed without creating another task.
4. Ensure dedupe cannot be bypassed by routing the same interaction to a second
   organization after a binding change. Preferred policy is one stable
   app+guild→org mapping that cannot be reassigned while replay IDs may recur,
   plus a retained tombstone. If product requirements allow remapping, use a
   shared durable interaction-ID ledger and explicitly design crash recovery
   across that ledger and the per-organization task transaction; SQLite files
   in different organizations do not provide one ordinary shared transaction.
5. Use an idempotency key derived from a fixed prefix, binding UUID and
   interaction ID, not user input. Persist only IDs, binding revision, digest,
   task ID and bounded status in the receipt record. Do not persist the raw
   interaction body, Discord interaction token, signature, or secret. The task
   input itself is already persisted by task creation and remains untrusted.

## Acknowledgement, privacy, and failure policy

Discord's current docs require the first interaction response within three
seconds; interaction tokens are valid for fifteen minutes. A command handler
must not wait for agent execution before acknowledging. The safest first-mode
is a short, bounded local authorize+dedupe+enqueue transaction followed by an
ephemeral accepted/denied initial response. A success acknowledgement must be
sent only after the task and replay identity are durable. If local storage is
busy or the commit fails, do not claim acceptance. Set a strict database
deadline inside the three-second budget and return a generic retryable failure
if durable acceptance cannot finish in time.

If the implementation needs to defer immediately and send a later follow-up,
Discord requires a deferred callback and then uses the interaction token for
follow-up webhooks. That token is a bearer capability: it would need encrypted,
short-lived persistence, strict task/binding association, redaction, expiry,
revocation behavior, and a durable outbox. The current verified PING endpoint
has none of those pieces. Keep follow-up delivery and posting task results to
Discord out of the first command slice unless the owner explicitly selects
that additional secret-lifecycle scope. Do not store an interaction token in
plaintext or logs.

For accepted responses, prefer ephemeral message visibility and return only a
generic accepted state plus a bounded task reference; never echo task text,
prompts, provider output, credentials, or internal error details. Denials for
unknown guild/channel/user should not reveal whether an organization or agent
exists. Persist audit reason codes and identifiers only; avoid raw command
text, signatures, request bodies, tokens, and permission bitfields in
diagnostics. The task input remains in the normal task store under its normal
retention policy. Rate-limit by binding and sender before expensive work, and
bound JSON nesting, options, string bytes, and response size. Discord's
application command schema permits at most 25 options and string option
`max_length` up to 6,000 characters; a first command should expose only one
string option with a lower agreed bound and also enforce Botbook's 32,768-byte
task limit after UTF-8 encoding.

## Acceptance tests required before dispatch is enabled

- Default-off; unknown/malformed key, invalid signature, wrong application ID,
  PING/non-command, unsupported type, DM, malformed snowflake, unknown command,
  excess option, oversized/nested payload, and stale/revoked binding fail
  closed before task creation.
- Exact app+guild+channel resolves exactly one configured org/room/fixed agent;
  same IDs in another org cannot cross tenant boundaries. Caller-supplied org,
  agent, profile, session, role, approval, and execution fields are rejected or
  ignored by a strict decoder, never used for routing/authority.
- Only allowlisted Discord senders may invoke through the member/write channel
  identity; admin/owner Discord permissions never produce Botbook admin authority.
  Revoked/expired service token, changed binding revision, removed sender,
  changed target profile/agent, or disabled binding blocks each call.
- Repeated same interaction ID + digest creates exactly one task and returns
  the same task reference. Same ID + changed digest conflicts without a second
  task. Revoke/revision race, process restart, lost initial ACK, task-commit
  crash window, audit failure rollback, and attempted cross-org remap are
  deterministic tests.
- Task creation is fixed to the binding's agent/room/session, `Execution::Agent`,
  no sharing, no caller-controlled routing fields, and approval required by
  default. Audit records local service actor separately from external sender;
  neither raw text nor interaction token appears in audit/diagnostics/receipt.
- Initial response is bounded and within the three-second deadline under a
  deterministic slow-store fixture; success is never sent before durable task
  acceptance. Duplicate, conflict, authorization denial, storage timeout, and
  generic retry response do not expose tenant/task existence across bindings.

## Owner decisions recorded in Q12

Q12 asks whether initial support is guild-only and fixed to one org per guild;
whether callers are explicit Discord-ID allowlist entries under a dedicated
member/write service actor or individually linked Botbook members; whether
every accepted task requires approval; whether initial ACK is synchronous and
ephemeral with no later result, or deferred with encrypted token/outbox support;
and whether active guild bindings may ever be reassigned to another org. The
recommended defaults above minimize identity and secret scope. No choice is
implemented by this design-only change.

## Official sources

- [Discord Receiving and Responding to Interactions](https://docs.discord.com/developers/interactions/receiving-and-responding) — signed interaction model, application/user/guild/channel fields, interaction types/callbacks, ephemeral responses, 3-second initial response deadline and 15-minute token lifetime.
- [Discord Application Commands](https://docs.discord.com/developers/interactions/application-commands) — slash command schema, contexts, permission defaults, option count and string limits.
- [Discord Interactions Overview](https://github.com/discord/discord-api-docs/blob/main/developers/interactions/overview.mdx) — signature verification over timestamp concatenated with raw request body.

These primary docs were checked on 2026-11-27. They describe Discord behavior;
they do not decide Botbook's tenant, principal, consent, approval, retention,
or replay policy.
