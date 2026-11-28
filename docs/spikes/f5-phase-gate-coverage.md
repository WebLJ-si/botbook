# F5 phase-gate coverage on `codex/f5-ready`

## Scope and branch boundary

This gate composes the verified F5 slices integrated onto `codex/f5-ready` on top
of the F3 schema39 base (`SCHEMA_VERSION = 43`, F5 migrations `040`–`043`),
along with `scripts/check-core.sh`. It only counts files and focused tests
present in this branch; separate F4 (`schema 49`) and F2 branches remain outside
this worktree. The source requirements are `docs/implementation-guide.md` lines
78–81.

## What the gate verifies here

`scripts/gate-f5.sh --run` first runs the Cargo-free selector and migration
lineage preflights across all ten composed F5 sub-gates, then runs:

1. `scripts/gate-f5-rich-blocks.sh --run` for bounded rich-block types,
   persistence/idempotency, API schema, text-fallback contract, and `040`
   lineage guard.
2. `scripts/gate-f5-slack-rich-blocks.sh --run` for the pure, bounded Slack
   rich-message serializer.
3. `scripts/gate-f5-discord-rich-blocks.sh --run` for the pure Discord
   serializer and shared Slack/Discord contract tests.
4. `scripts/gate-f5-telegram-rich-blocks.sh --run` for the pure Telegram
   rich-block fallback formatter over UTF-16 chunking.
5. `scripts/gate-f5-discord-interactions.sh --run` for default-off Ed25519
   signed Discord `PING` ingress and bounded guild chat-input command
   candidate decoding (returns `501` without persistence or dispatch).
6. `scripts/gate-f5-remote-desktop.sh --run` for task-bound view-first remote
   desktop lease metadata and separate control grants (`041`).
7. `scripts/gate-f5-node-certificates.sh` for organization-local approved node
   certificate SHA-256 fingerprint pins (`042`) and `scripts/check-f5-node-migration-lineage.py`.
8. `scripts/gate-f5-node-mtls-transfer.sh --run` for loopback Rustls mTLS
   pin-checked transfer proof.
9. `scripts/gate-f5-mtls-artifact-handoff.sh --run` for task-scoped `BBAR`
   remote artifact grants and receipts (`043`) and migration reset (`22 -> 43`).
10. `scripts/gate-f5-composio-policy.sh --run` for the non-executable,
    fail-closed Composio action policy contract (Composio disabled for v1 per Q17).
11. `scripts/check-core.sh` for mandatory formatting, Clippy, workspace tests,
    cargo-deny, build, and the eight process smokes.

`scripts/gate-f5.sh --check-only` (alias `--check-selectors`) runs only static
selector and lineage preflights and never invokes Cargo. `scripts/test-gate-f5.sh`
and `scripts/test-gate-f5-node-certificates.sh` build temporary fake-Cargo
fixtures to prove `--check-only` / `--check-selectors` never invoke Cargo and
fail closed when required selectors or disclaimers are missing.

## Acceptance still missing on this branch

| Implementation-guide requirement | Current branch evidence | Status |
| --- | --- | --- |
| Rich blocks | Schema (`040`), persistence, and pure Slack/Discord/Telegram payload formatters; client sandbox renderer and persisted-message channel delivery are absent. | PARTIAL |
| Browser/computer use | Q15 answered 2026-11-28 (read/view-first, disabled by default for v1); no browser runtime/tool exists. | NOT DONE |
| Remote desktop | Task-bound view-first lease and separate control-grant metadata (`041`, Q10 answered 2026-11-28); live RDP/VNC stream, active indicator, and revocation closure are absent. | PARTIAL |
| Discord | Pure rich-block serializer plus Ed25519 PING and command-candidate decoder (`501`); Q12 answered 2026-11-28 (guild-only allowlist), dispatch/ledger/delivery absent. | PARTIAL |
| Slack | Pure Block Kit serializer only; signed ingress, delivery, and extension smoke are absent. | PARTIAL |
| Telegram rich-block fallback | Pure formatter over shared fallback and UTF-16 chunker; persisted rich-block delivery and extension smoke are absent. | PARTIAL |
| Remote nodes | Approved SHA-256 leaf pins (`042`), loopback mTLS transfer proof, and remote artifact handoff (`043`); Q14 answered 2026-11-28 (outbound mTLS manual pin), daemon listener/key provisioning absent. | PARTIAL |
| Dashboard agent | Q16 design packet only; no runtime or invocation/data contract. | NOT DONE |
| Composio | Non-executable fail-closed core policy contract only; Q17 answered 2026-11-28 (disabled for personal-use v1, no adapter/keys). | PARTIAL (disabled v1) |
| Optional module defaults and per-extension smoke | Focused unit/API/loopback gates do not cover live extension end-to-end runtime smokes. | NOT DONE |

The phase gate exits 1 after running all local focused gates and `check-core.sh`
and prints this status matrix. This is intentional: unimplemented runtime
transports and browser/dashboard runtimes remain NOT DONE / COULD NOT TEST.
