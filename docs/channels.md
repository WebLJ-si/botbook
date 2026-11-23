# Optional channel reference transport

`botbook-channels` supplies a Channel codec contract and a Telegram Bot API transport. The transport and default-off configuration API exist; **daemon activation/delivery integration is not implemented yet**. No Telegram account was contacted and no real message was sent. The daemon cannot start this transport yet. Encrypted credentials and a scoped identity reference are implemented; durable ingest/outbox and activation are next.

## Default and boundaries

`Telegram::default()` is disabled: receive returns an empty batch without constructing a client, decode ignores payloads, and send fails channel_unavailable. Enabling the library object requires an explicitly supplied, syntax-validated Secret token. That is not sufficient authorization to operate the full server.

Production transport fixes its origin to https://api.telegram.org, requires HTTPS, disables redirects/system proxies/retries, uses connect/total timeouts, and caps response data at 1 MiB. Reqwest error values (which can include the Bot API credential URL) are discarded in favor of stable redacted errors. Tokens never appear in returned errors. Tests may use a private loopback origin through a private test call; no API accepts an arbitrary origin.

Inbound message text is marked untrusted_data. Bot-authored/non-text updates are ignored. Sender policy defaults to deny and maps an explicitly allowed chat/user to one configured session; ambiguous duplicate mappings deny. It does not grant server permissions: the later gateway must also validate a scoped non-admin server identity and session authorization.

## Polling and delivery contract

getUpdates requests only message updates, limit 20, ten-second long poll. The returned PollBatch contains messages and next_offset; the offset includes ignored bot/non-text updates. The caller must persist/acknowledge that offset **only after durably accepting or ignoring the entire batch**. Duplicate ingest needs a stable channel/update idempotency key.

Outgoing content is plain text: no parse_mode/entities and link previews disabled. Text is split conservatively to at most 4096 UTF-16 units per chunk, preserving UTF-8. Input/output caps bound allocation. No automatic retry occurs after ambiguous delivery; the library's multi-chunk convenience method can partially deliver before failing. Daemon integration must journal individual chunks, record uncertainty and avoid silently resending them after restart.

## Evidence

Five channel tests run in the normal workspace checks: disabled behavior, sender/ambiguous policy and Unicode splitting, actual loopback HTTP send/error redaction, polling past ignored updates, and redirect credential-forwarding prevention. These do not prove real Telegram account access, limits or end-to-end daemon delivery.

Primary API source: https://core.telegram.org/bots/api (getUpdates, Update, sendMessage, LinkPreviewOptions). Reqwest 0.13.5 builder/response APIs were checked against installed source; Tokio I/O was checked against the offline Tokio tutorial and actual installed behavior. TLS root dataset webpki-root-certs 1.0.12 uses CDLA-Permissive-2.0; a package/version-specific cargo-deny exception is documented and the supplier license is retained under third-party-notices and copied into the image. This does not choose a project license.

## Configuration API (always creates disabled state)

Admin-only `GET/POST /v1/orgs/{org}/channels/telegram`, `GET /.../{channel}`, and `POST /.../{channel}/service-token` provide metadata/configuration and service-token rotation. Creation takes name, session_id, chat_id, allowed_users, bot_token, service_token and require_approval (default true). The DTO rejects an enabled field; no activation endpoint exists at this milestone.

The bot token is AEAD-encrypted with channel/purpose binding. A hidden hash prevents two configurations in one organization from polling the same bot. At most eight distinct bot configurations are allowed; each currently maps one chat/session, with up to 1000 explicit user IDs. No credential values/ciphertexts/hashes are returned by API reads or creation.

The service token must authenticate as **member + write**, never owner/admin/reader. Configuration stores its identifier and immutable user ID, not the raw server token. Future worker lookups recheck expiry/revocation/current role and scope. Replacement is allowed only for a valid token of that same member identity, preventing authority escalation and keeping ingest idempotency stable across credential rotation. Revocation stops runtime credential access. The stored token ID is never accepted as an HTTP bearer credential.

The trusted runtime credential accessor and enable flag exist for internal tests/future wiring, not as an exposed activation route. All configuration, rotation and state changes are audited. Tests use synthetic credentials and perform no provider calls.
