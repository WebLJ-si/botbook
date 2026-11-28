# F5 Telegram rich-block payload adapter

## Scope

The shared rich-block contract already validates typed chart, image-reference,
and fixed-component data and supplies accessible alt-text fallback for
text-only channels. The Telegram transport already creates plain
`sendMessage` text payloads, disables link previews, and splits text at the
Bot API's UTF-16 message boundary. This slice composes those existing
contracts in `crates/channels/src/telegram_rich.rs`.

`render_telegram_message_payloads` accepts a caller-provided chat ID, content,
and validated-block candidate, then returns local JSON payload values. Every
rich block uses the shared fallback text. The existing Telegram formatter
performs the same bounded Unicode-safe chunking as ordinary text sends. The
formatter emits no parse mode or explicit message entities, disables link
previews, and never resolves an image artifact ID to a URL or file.

This function has no network client or token parameter, does not activate the
channel, and is not wired into persisted collaboration-message delivery. The
chat ID is only copied to the output payload; authorization remains the
responsibility of a future caller. No user-visible policy decision is needed
for this formatter-only boundary.

Telegram's official [`sendMessage` Bot API](https://core.telegram.org/bots/api#sendmessage)
documents text from 1 to 4096 characters after entity parsing and the
`link_preview_options` field. The project reuses its existing UTF-16-bounded
chunker and disables previews; this slice does not add Telegram-specific rich
message entities or media methods.

## Acceptance coverage

`scripts/gate-f5-telegram-rich-blocks.sh` owns four test selectors:

- each supported block kind keeps its accessible shared fallback;
- fallback text is split without breaking Unicode and every chunk remains
  within 4096 UTF-16 code units;
- markup-like text stays literal, payloads omit parse-mode/entities, and image
  artifact IDs are not serialized or resolved;
- output is deterministic and bounded for a core-limit message, while invalid
  block input is rejected.

The top-level `scripts/gate-f5.sh` preflights and runs this gate with the other
local F5 formatter gates. Its fake-Cargo self-test checks that check-only does
not invoke Cargo and missing Telegram selectors fail closed.

## Limits

This does not implement Telegram sending, persistence reads, destination
authorization, retries, rate limits, or a per-extension end-to-end smoke. It
does not prove a live Telegram Bot API response. The F5 phase remains NOT DONE
until every guide requirement has evidence on an integrated branch.
