# Optional Telegram channel

`botbook-channels` supplies the codec and bounded Telegram Bot API transport. The daemon now includes explicit activation, durable ingest, task execution/approval and journaled replies. All channels are disabled on creation. Tests use fake transports and private loopback HTTP fixtures; no real Telegram account was contacted or message sent. Real-account operation remains unverified.

## Default and boundaries

`Telegram::default()` is disabled: receive returns an empty batch without constructing a client, decode ignores payloads, and send fails channel_unavailable. Enabling the library object requires an explicitly supplied, syntax-validated Secret token. That is not sufficient authorization to operate the full server.

Production transport fixes its origin to https://api.telegram.org, requires HTTPS, disables redirects/system proxies/retries, uses connect/total timeouts, and caps response data at 1 MiB. Reqwest error values (which can include the Bot API credential URL) are discarded in favor of stable redacted errors. Tokens never appear in returned errors. Tests may use a private loopback origin through a private test call; no API accepts an arbitrary origin.

Inbound message text is marked untrusted_data. Bot-authored/non-text updates are ignored. Sender policy defaults to deny and maps an explicitly allowed chat/user to one configured session; ambiguous duplicate mappings deny. The gateway independently validates a scoped member/write server identity and session authorization. Content never supplies roles or server authority.

## Polling and delivery contract

getUpdates requests only message updates, limit 20, ten-second long poll. The returned PollBatch contains messages, received_updates and next_offset; the offset includes ignored bot/non-text updates. The caller must persist/acknowledge that offset **only after durably accepting or ignoring the entire batch**. The store uses stable channel/update idempotency keys under an immutable service identity. Inbox records survive restart and service-token rotation. A replay cannot append duplicate task/history rows. After six days without updates the poll cursor resets while the durable inbox remains, accommodating Telegram randomized update IDs after prolonged inactivity.

Outgoing content is plain text: no parse_mode/entities and link previews disabled. Text is split conservatively to at most 4096 UTF-16 units per chunk, preserving UTF-8. Input/output caps bound allocation. No automatic retry occurs after ambiguous delivery; the library's multi-chunk convenience method can partially deliver before failing. The daemon journals each chunk separately: pending → inflight → sent or uncertain. It commits inflight before sending, finalizes an issued request even after disable/revocation, and converts interrupted inflight deliveries to uncertain at startup. Uncertainty blocks later sends for that channel until an administrator resolves it. There is no automatic retry after an ambiguous outcome.

## Evidence

Five channel tests run in the normal workspace checks: disabled behavior, sender/ambiguous policy and Unicode splitting, actual loopback HTTP send/error redaction, polling past ignored updates, and redirect credential-forwarding prevention. Additional gateway/store tests cover full fake ingest → approval/execution → chunked reply, replay, cursor acknowledgement, revocation, restart uncertainty and explicit resolution. Supervisor tests verify cooperative stop waits for issued blocking work/finalization. API tests activate and resolve against a router without starting network workers. These do not prove real Telegram account access or provider limits.

Primary API source: https://core.telegram.org/bots/api (getUpdates, Update, sendMessage, LinkPreviewOptions). Reqwest 0.13.5 builder/response APIs were checked against installed source; Tokio I/O was checked against the offline Tokio tutorial and actual installed behavior. TLS root dataset webpki-root-certs 1.0.12 uses CDLA-Permissive-2.0; a package/version-specific cargo-deny exception is documented and the supplier license is retained under third-party-notices and copied into the image. This does not choose a project license.

## Configuration API (always creates disabled state)

Admin-only `GET/POST /v1/orgs/{org}/channels/telegram`, `GET /.../{channel}`, and `POST /.../{channel}/service-token` provide metadata/configuration and service-token rotation. Creation takes name, session_id, chat_id, allowed_users, bot_token, service_token and require_approval (default true). The create DTO rejects an enabled field. An administrator must separately activate the channel.

The bot token is AEAD-encrypted with channel/purpose binding. A hidden hash prevents two configurations in one organization from polling the same bot. At most eight distinct bot configurations are allowed; each currently maps one chat/session, with up to 1000 explicit user IDs. No credential values/ciphertexts/hashes are returned by API reads or creation.

The service token must authenticate as **member + write**, never owner/admin/reader. Configuration stores its identifier and immutable user ID, not the raw server token. Every worker cycle and storage mutation rechecks enabled state, expiry/revocation/current role and scope. Replacement is allowed only for a valid token of that same member identity, preventing authority escalation and keeping ingest idempotency stable across credential rotation. Revocation stops runtime credential access. The stored token ID is never accepted as an HTTP bearer credential.

All configuration, rotation and state changes are audited. Tests use synthetic credentials and perform no provider calls.

## Activation and recovery API

- `POST /v1/orgs/{org}/channels/telegram/{channel}/enabled`, `{enabled:true|false}`: admin-only activation; disabled configuration is inert. Do not enable fixture credentials on a running daemon: enabled channels construct a real fixed-origin provider client.
- `GET /.../{channel}/deliveries`: admin-only latest delivery metadata, without reply text or bot credentials.
- `POST /.../{channel}/deliveries/{delivery}/resolve`, `{delivered:true|false}`: resolve only uncertain records. True marks sent without a remote message ID; false explicitly returns the chunk to pending. Choosing false can duplicate a remotely delivered message. This is an operator decision, never an automatic retry.
- `POST /v1/orgs/{org}/tasks/{task}/approve` or `/reject`: admin execution decisions. Rejection persists failed/approval_rejected, unblocks the next session task, and becomes a localized error reply. The production gateway currently uses English error labels; the internal gateway also supports Slovenian, with persistent per-channel language preference still pending.

## Daemon lifecycle

At most eight enabled configurations each have supervised poll/delivery workers. Poll and delivery recheck service authority on each cycle. The poll offset advances only after the entire received batch is durably accepted or intentionally ignored, including non-text/bot updates. Delivery attempts one chunk per second; failures back off, including a longer delay for rate limiting. Generic last-operation status changes are persisted without repeating identical audit entries.

Disable signals workers between cycles. An already issued long poll/send is allowed to finish; storage rechecks reject new ingest/claims after committed disable or revocation. Disable does not cancel already authorized queued tasks. A rapid re-enable waits for the previous workers to join and recover their channel before replacements start. Shutdown signals all groups and joins both workers before recovering inflight state; the daemon lock remains held. HTTP calls have a twenty-second total timeout, so shutdown with an active channel can exceed the HTTP connection drainage deadline. Supervisor/fatal-storage failures stop the daemon rather than detaching mutators.

API blocking operations reserve lifecycle slots before submission. Once stopping, new submissions return service_stopping/503, existing operations remain tracked even if their HTTP handler is cancelled, and the daemon holds its lock until they finish. This preserves storage ownership during graceful restarts; it does not make process-kill or power-loss shutdown graceful.
