# F5 Slack rich-message adapter

## Scope

This slice adapts the validated Botbook rich collaboration message contract from `botbook-core` to Slack Block Kit message fields. It is a pure formatter in `crates/channels/src/slack_rich.rs`; it has no HTTP client, token handling, channel/destination field, artifact lookup, listener, or channel activation. Destination authorization remains with a separate future caller. The generic rich-block contract remains the source of validation and accessible alt-text fallback.

Each output contains the full rendered plain-text fallback at top-level `text` and bounded Slack `section` blocks. Section text uses Slack `plain_text`, never caller-provided Markdown. The top-level fallback disables `mrkdwn`, name linking, and unfurls so untrusted message text cannot trigger mentions or external link fetching. Charts and fixed custom elements are rendered as textual sections. Images stay represented by their alt text because an artifact ID is not a Slack file ID or safe public URL; adding image resolution requires a separate authorized adapter contract.

## Bounds and behavior

- At most 50 section blocks per message.
- At most 3,000 UTF-16 code units per section text object, a conservative interpretation of Slack's 3,000-character ceiling.
- At most 40,000 UTF-16 code units in the top-level text fallback.
- At most 128 KiB of serialized JSON.
- Text chunking uses Unicode character boundaries. If the fixed block limit cannot contain the validated input, the formatter rejects the message rather than truncating it.
- No interactive controls, mentions, links, file uploads, public URLs, network requests, or Slack credentials are generated.

## Verification

Focused selectors in `scripts/gate-f5-slack-rich-blocks.sh` cover typed chart/component formatting, image alt fallback, literal markup/mention handling, Unicode chunking, invalid/oversized input rejection, largest valid core messages, determinism, and payload bounds. The gate's `--check-only` mode is static; `--run` invokes eight `botbook-channels` tests.

Verification passed on the final source tree: all eight focused selectors, `cargo fmt --all -- --check`, workspace Clippy (`-D warnings`), `cargo test --workspace` (137 store tests plus all workspace/doc tests), `cargo deny check`, and `scripts/gate-f3.sh` exit 0 including its process smokes. Disk stayed above the 5 GiB floor. Slack service behavior and a live workspace were not tested. The adapter alone does not satisfy the full Slack channel requirement or F5 phase gate.

## References

- Slack `chat.postMessage`: <https://docs.slack.dev/reference/methods/chat.postMessage/>. Slack recommends a top-level `text` fallback for notifications/accessibility when using blocks; text over 40,000 characters is truncated.
- Slack Block Kit section block: <https://docs.slack.dev/reference/block-kit/blocks/section-block/>. Section text accepts 1–3,000 characters.
- Slack Block Kit blocks: <https://docs.slack.dev/reference/block-kit/blocks/>. Messages allow up to 50 blocks.
- Local Rust API guidance read before implementation: `Library/Programming/Rust/Rust API Guidelines/interoperability.md` (C-SERDE). Existing project code confirms `serde` and `serde_json` are already dependencies of `botbook-channels`.
