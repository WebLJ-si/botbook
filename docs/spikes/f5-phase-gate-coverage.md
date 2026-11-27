# F5 phase-gate coverage on the current branch

## Scope and branch boundary

This gate is based on the pushed F5 phase-gate tip plus the pure Discord and
Telegram serializers and cross-adapter contract tests added on this branch. It
only counts files and focused tests present here; it does not inspect, run, or infer
results from sibling worktrees or feature branches. The source requirements
are `docs/implementation-guide.md` lines 78–81.

## What the gate can verify here

`scripts/gate-f5.sh --run` first checks the selector inventories owned by the
four present F5 focused gates, then runs:

1. `scripts/gate-f5-rich-blocks.sh --run` for bounded rich-block types,
   persistence/idempotency, API schema and text fallback contract.
2. `scripts/gate-f5-slack-rich-blocks.sh --run` for the pure, bounded Slack
   rich-message serializer.
3. `scripts/gate-f5-discord-rich-blocks.sh --run` for the pure Discord
   serializer and shared Slack/Discord fallback, mentions, image-alt,
   determinism, cap and invalid-input contract.
4. `scripts/gate-f5-telegram-rich-blocks.sh --run` for the pure Telegram
   formatter over the validated fallback plus Telegram's existing UTF-16
   chunking and link-preview suppression.
5. `scripts/check-core.sh` for mandatory formatting, Clippy, workspace tests,
   cargo-deny, build and the existing process smoke suite.

`scripts/gate-f5.sh --check-only` runs only static selector preflights and
never invokes Cargo. `scripts/test-gate-f5.sh` builds a small temporary fixture
with a fake Cargo executable to prove that check-only is Cargo-free and that
removing required Slack, Discord shared-contract, or Telegram selectors fails
closed.
The temporary fixture is deleted on exit.

## Acceptance still missing on this branch

| Implementation-guide requirement | Current branch evidence | Status |
| --- | --- | --- |
| Rich blocks | Schema/persistence and pure Slack/Discord/Telegram formatter gates exist; client sandbox renderer and persisted-message channel delivery do not. | PARTIAL |
| Browser/computer use | Q15 design packet only; no browser runtime/action contract. | NOT DONE |
| Remote desktop | No active-session transport/lifecycle gate or complete implementation in this branch. | NOT DONE |
| Discord | Pure bounded serializer and cross-adapter contract tests are present. Signed ingress, task dispatch, outbound delivery and extension smoke are absent. | PARTIAL |
| Slack | Pure serializer only; no signed ingress/outbound delivery smoke in this branch. | PARTIAL |
| Telegram rich-block fallback | Pure formatter composes the shared accessible fallback with existing bounded Telegram text payloads. Delivery of persisted rich blocks and an extension smoke are absent. | PARTIAL |
| Remote nodes | No node agent/mTLS transfer implementation or checksum smoke in this branch. | NOT DONE |
| Dashboard agent | Q16 design packet only; no runtime or invocation/data contract. | NOT DONE |
| Composio | Q17 design packet only; no runtime/action execution. | NOT DONE |
| Optional module defaults and per-extension smoke | These formatter-focused gates do not establish all module defaults or extension end-to-end smokes. | NOT DONE |

The phase gate exits 1 after successful local checks and prints this
branch-local NOT DONE matrix. This is intentional: passing workspace and
focused tests does not satisfy the full F5 guide. Open owner decisions remain
open and do not authorize runtime behavior.

## Verification boundary

The Discord serializer emits JSON only. The gate does not expose a listener, contact a service, use credentials,
launch Docker or run any code from another branch. A future integrated F5
branch must add its own focused selector gates and extension smoke tests, then
update this matrix from evidence on that integrated branch. Q10, Q12, Q14,
Q15, Q16 and Q17 remain separate scope/policy inputs where applicable.

## Verification state on this branch

Final verification on the preceding Discord-only base completed:

- `sh scripts/gate-f5-discord-rich-blocks.sh --run` passed six serializer
  unit selectors and five shared Slack/Discord contract selectors.
- `cargo fmt --all -- --check`, workspace Clippy with `-D warnings`,
  `cargo test --workspace` (all unit, integration and doc suites), and
  `cargo deny check` passed. Cargo-deny emitted existing duplicate-crate and
  unmatched-license warnings; advisories, bans, licenses and sources are OK.
- `sh scripts/gate-f3.sh` passed focused selectors, `check-core.sh` and actual
  process smokes with exit 0.
- `sh scripts/gate-f5.sh --run` passed all three focused gates on that base,
  `check-core.sh` and process smokes, printed the branch-local NOT DONE matrix,
  and exited 1 as intended because F5 acceptance remains incomplete.
- `sh scripts/gate-f5-discord-rich-blocks.sh --check-only`,
  `sh scripts/gate-f5.sh --check-only`, `sh scripts/test-gate-f5.sh`, shell
  syntax checks, `rustfmt --edition 2024 --check`, and `git diff --check`
  passed.

Cargo used one build job and incremental compilation off, with the assigned
warm target cache and a temporary local `target` symlink for process-smoke
paths. The symlink was removed after the gates. Free disk remained above the
5 GiB floor. No Discord request, credentials, external channel, Docker or
sibling worktree was used. This verifies payload serialization only; Discord
signed ingress, dispatch, delivery, artifact URL resolution and an extension
smoke remain NOT DONE / COULD NOT TEST.

The Telegram adapter added on this branch is not covered by that recorded
verification. It only creates local `sendMessage` JSON values from the shared
text fallback and the existing text chunker; no Telegram request, artifact
resolution, persisted-message delivery wiring, token, or extension smoke is
included.

## Telegram adapter verification on this branch

On commit `b858e2d`, the four Telegram selectors, `cargo fmt --all -- --check`,
workspace Clippy (`-D warnings`), `cargo test --workspace`, and `cargo deny
check` passed. The inherited `scripts/gate-f3.sh` passed selectors,
`check-core.sh`, and process smokes with exit 0. `scripts/gate-f5.sh --run`
passed all four focused gates, `check-core.sh`, and process smokes, then exited
1 only after printing the F5 NOT DONE matrix. `scripts/test-gate-f5.sh`,
`--check-only`, shell syntax, direct rustfmt checks, and `git diff --check`
passed. Cargo-deny exited 0 with existing duplicate-crate and unmatched
license warnings. Verification reused the idle F4 warm target cache with one
Cargo job and incremental/debug data disabled; free disk stayed above 9 GiB.
The temporary target symlink was removed. No Telegram request, credential,
artifact resolution, channel activation, Docker operation, or extension smoke
was run.
