# F5 Discord outbound rich-block adapter

Status: bounded pure serializer implemented and tested. Six focused tests,
workspace fmt, Clippy, tests, cargo-deny and the inherited F3 gate passed.
Discord outbound delivery remains NOT DONE / COULD NOT TEST. This slice does
not add an HTTP client, bot token, endpoint, event handling, artifact fetch, or
channel activation.

## Contract

`botbook_channels::discord_rich::render_discord_message_payloads` validates with
the existing core rich-block contract, then produces bounded JSON payloads for
Discord's Create Message shape. Charts and the fixed status-badge, metric-card,
and key/value-list elements become simple embeds only when every embed field and
the aggregate embed text fit Discord's limits. Image blocks remain fallback text
because their UUID is not a Discord attachment URL and this slice does not have
an authorized artifact resolver. Any embed that cannot fit is represented by
the block's required alt text instead of truncation or data loss.

The text fallback is retained in `content`; it is split on Unicode character
boundaries into chunks of at most 2,000 characters. Each payload includes an
empty `allowed_mentions.parse` list so untrusted message text cannot trigger
Discord user, role, or everyone mentions. The total output is bounded to 32
messages and 128 KiB of serialized JSON. Invalid core blocks or content outside
the core contract fail closed.

Discord's official [Message Resource](https://docs.discord.com/developers/resources/message)
documents message content up to 2,000 characters, up to 10 embeds, and aggregate
embed text of 6,000 characters; embed title is limited to 256 characters,
description to 4,096, fields to 25, field names to 256, and field values to
1,024. The same reference documents `allowed_mentions.parse: []` as disabling
all mention parsing. This adapter uses stricter limits inherited from the
Botbook block contract and rechecks the Discord-specific limits before
serializing.

## Scope and acceptance

The pure tests cover supported block mapping, image fallback, disabled mention
parsing, embed-group boundaries, unicode-safe content splitting, Discord
embed-budget fallback, and rejection of invalid or unbounded values.
`sh scripts/gate-f5-discord-rich-blocks.sh --run` passed all six selectors;
`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace`, `cargo deny check`, and `sh scripts/gate-f3.sh`
also passed. Cargo deny emitted existing duplicate dependency and unmatched
license allowance warnings; advisories, bans, licenses, and sources passed. The
gate also has a no-Cargo selector check.

The adapter does not send or retry messages, resolve organization artifact
access, upload files, manage Discord bindings or secrets, or enforce live Discord
permissions/rate limits. Those require separate transport and authorization
work; no delivery claim follows from serialization tests.
