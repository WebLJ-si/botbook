# F5 Discord interaction endpoint (PING and bounded command candidate ingress)

Status: bounded, default-off PING ingress and signed, side-effect-free guild
chat-input command candidate decoding (returning `501` without persistence or
dispatch) are implemented and locally verified. Command authorization,
dispatch, replay persistence and a publicly reachable Discord endpoint remain
NOT DONE / COULD NOT TEST.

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
handler parse JSON with duplicate-key rejection. It returns only `{"type":1}`
(PONG) for PING. A type-2 application command is decoded as a candidate only
when it is version 1, guild-scoped, chat-input, has canonical decimal-string
snowflakes and a guild `member.user.id`, and contains at most 25 unique flat
string options. Command and option names use a bounded lowercase ASCII subset;
option strings are limited to 6,000 UTF-16 code units. An optional supplied
interaction context must be GUILD, and an optional command-registration guild
ID must match the interaction guild. Candidate decoding carries external IDs
and bounded text only; it does not establish an app/org binding, authorization,
command allowlist, or task destination. Valid candidates still receive `501`
because dispatch is unimplemented. Malformed signed JSON or command shapes get
`400`, unsupported interaction types get `501`, bad/missing/stale signature data
gets `401`, and oversized bodies get `413`. The route does not echo request
fields, log payloads, create tasks, call a provider, access a bot token, or
perform application database operations. The global HTTP failure diagnostic
middleware explicitly skips this path so unauthenticated failures also have no
diagnostic DB writes.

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
free PING response. Candidate decoding is not command authorization. Q12 must
select the exact command/option schema and allowlist, guild/app-to-organization
binding, user and role policy, destination, replay/idempotency ledger and crash
recovery, and the initial/follow-up response contract before any task dispatch
or durable write is implemented.

## Verification

`sh scripts/gate-f5-discord-interactions.sh --check-only` verifies all twelve
focused API selectors without invoking Cargo, and
`sh scripts/gate-f5-discord-interactions.sh --run` passes all twelve selectors
using deterministic in-memory Ed25519 keys. The tests cover application key
parsing, PING→PONG without store writes, typed bounded guild command candidate
extraction, signed candidate `501` responses without persistence, malformed
command shape rejections, duplicate JSON key rejections, default-disabled `404`
behavior, signature/header failures before JSON parse, stale/duplicate
signature headers, oversized body/content-length rejections, and non-PING /
malformed JSON rejections. Workspace verification passes `cargo fmt --all --
--check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, and `cargo deny check` (with existing duplicate-crate
and unmatched-license warnings; advisories, bans, licenses, and sources pass).
