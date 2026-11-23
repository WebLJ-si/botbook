# Optional channel reference transport

`botbook-channels` supplies a Channel codec contract and a Telegram Bot API transport. This milestone is a library, **not yet a daemon activation/configuration API**. No Telegram account was contacted and no real message was sent. The daemon cannot start this transport yet; integration with encrypted credentials, durable ingest/outbox and a scoped server identity is next.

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
