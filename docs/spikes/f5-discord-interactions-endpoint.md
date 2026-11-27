# F5 Discord interaction PING endpoint

Status: bounded, default-off PING ingress implemented and verified. Commands,
task dispatch and a publicly reachable Discord endpoint remain NOT DONE /
COULD NOT TEST.

## Contract

The daemon reads the optional, non-secret `DISCORD_APPLICATION_PUBLIC_KEY`
configuration as exactly 64 hexadecimal characters encoding one 32-byte
Ed25519 public key. Missing configuration leaves `/v1/discord/interactions`
disabled (404). Malformed configuration fails startup without echoing the
value. The API's explicit-key router builder supports deterministic in-process
tests and other future configuration surfaces.

For an enabled route, the handler accepts only one ASCII value for each of
`X-Signature-Timestamp` and `X-Signature-Ed25519`. Timestamps must be canonical
decimal Unix seconds within five minutes of local time; signatures must be
exactly 64 bytes represented by 128 hexadecimal characters. Axum's bounded
body reader caps raw data at 64 KiB before JSON parsing; a valid declared
`Content-Length` over that cap is rejected before reading the body, and the
streaming body reader also enforces the cap if length is absent. The Ed25519 signature
is checked using the configured public key over the exact timestamp bytes
followed by the exact raw body bytes. Only after a valid signature does the
handler parse enough JSON to recognize integer `type: 1`. It returns only
`{"type":1}` (PONG); valid non-PING interactions get `501`, malformed signed
JSON gets `400`, bad/missing/stale signature data gets `401`, and oversized
bodies get `413`. It never echoes request fields, logs request payloads, creates
tasks, calls a provider, accesses a bot token, or performs application database
operations. The global HTTP failure diagnostic middleware explicitly skips
this path so unauthenticated failures also have no diagnostic DB writes.

The API uses the already-locked workspace `ring 0.17.14` Ed25519 verifier. The
only new runtime configuration is a public verification key, not a bot token.
The exact dependency API is [`UnparsedPublicKey::verify`](https://docs.rs/ring/0.17.14/ring/signature/struct.UnparsedPublicKey.html).
The source of the signing contract is Discord's official
[Interactions Overview](https://github.com/discord/discord-api-docs/blob/main/developers/interactions/overview.mdx)
and [Receiving and Responding](https://docs.discord.com/developers/interactions/receiving-and-responding): Discord requires the two signature headers and
shows verification over timestamp concatenated with raw body; interaction type
1 is PING and callback type 1 is PONG. The five-minute timestamp window is a
local replay/skew bound, not a Discord-documented freshness guarantee.

## Deployment limits and acceptance

The existing daemon rejects non-loopback `BIND_ADDR`, and this slice adds no
public listener, proxy configuration, TLS termination, rate limit, or durable
interaction replay ledger. A deployer still needs a reviewed secure public
ingress path. The timestamp bound prevents old captures but does not deduplicate
valid requests inside the window; this is acceptable only for the side-effect
free PING response. Any future commands need durable interaction-ID/digest
claims before dispatch and separate authorization/tenant binding.

`sh scripts/gate-f5-discord-interactions.sh --check-only` verifies all eight
focused API selectors without Cargo. `--run` passed those selectors. Tests use
a deterministic in-memory Ed25519 key and assert PONG output, default-off
behavior, strict key/header parsing, exact signed bytes, stale timestamp denial,
size bounds, malformed JSON/signature order, unsupported interaction rejection,
no task creation, and no diagnostic events. Final checks passed:
`cargo fmt --all -- --check`, workspace Clippy (`-D warnings`),
`cargo test --workspace`, `cargo deny check`, this focused gate, and
`scripts/gate-f3.sh` including its process smokes. Cargo deny emitted existing
duplicate-crate and unmatched-license warnings; advisories, bans, licenses and
sources passed.
