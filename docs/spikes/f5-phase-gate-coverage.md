# F5 phase-gate coverage on the current branch

## Scope and branch boundary

This gate is based on the pushed F5 dashboard-agent acceptance tip and only
counts files and focused tests present in this branch. It does not inspect,
run, or infer results from sibling worktrees or feature branches. The source
requirements are `docs/implementation-guide.md` lines 78–81.

## What the gate can verify here

`scripts/gate-f5.sh --run` first checks the selector inventories owned by the
two present F5 focused gates, then runs:

1. `scripts/gate-f5-rich-blocks.sh --run` for bounded rich-block types,
   persistence/idempotency, API schema and text fallback contract.
2. `scripts/gate-f5-slack-rich-blocks.sh --run` for the pure, bounded Slack
   rich-message serializer.
3. `scripts/check-core.sh` for mandatory formatting, Clippy, workspace tests,
   cargo-deny, build and the existing process smoke suite.

`scripts/gate-f5.sh --check-only` runs only static selector preflights and
never invokes Cargo. `scripts/test-gate-f5.sh` builds a small temporary fixture
with a fake Cargo executable to prove both that check-only is Cargo-free and
that removing a required selector fails closed. The temporary fixture is
deleted on exit.

## Acceptance still missing on this branch

| Implementation-guide requirement | Current branch evidence | Status |
| --- | --- | --- |
| Rich blocks | Schema/persistence and pure Slack formatter gates exist; client sandbox renderer and channel fallback delivery do not. | PARTIAL |
| Browser/computer use | Q15 design packet only; no browser runtime/action contract. | NOT DONE |
| Remote desktop | No active-session transport/lifecycle gate or complete implementation in this branch. | NOT DONE |
| Discord | No Discord channel/task-dispatch module or extension smoke in this branch. | NOT DONE |
| Slack | Pure serializer only; no signed ingress/outbound delivery smoke in this branch. | PARTIAL |
| Remote nodes | No node agent/mTLS transfer implementation or checksum smoke in this branch. | NOT DONE |
| Dashboard agent | Q16 design packet only; no runtime or invocation/data contract. | NOT DONE |
| Composio | Q17 design packet only; no runtime/action execution. | NOT DONE |
| Optional module defaults and per-extension smoke | The two focused gates do not establish all module defaults or extension end-to-end smokes. | NOT DONE |

The phase gate exits 1 after successful local checks and prints this
branch-local NOT DONE matrix. This is intentional: passing workspace and
focused tests does not satisfy the full F5 guide. Open owner decisions remain
open and do not authorize runtime behavior.

## Verification boundary

The gate does not expose a listener, contact a service, use credentials,
launch Docker or run any code from another branch. A future integrated F5
branch must add its own focused selector gates and extension smoke tests, then
update this matrix from evidence on that integrated branch. Q10, Q12, Q14,
Q15, Q16 and Q17 remain separate scope/policy inputs where applicable.

## Verification on this branch

The following completed on the final source tree:

- `sh scripts/gate-f5-rich-blocks.sh --run` passed its core, store, API,
  OpenAPI, migration and sibling-lineage selectors.
- `sh scripts/gate-f5-slack-rich-blocks.sh --run` passed all eight selectors.
- `cargo fmt --all -- --check`, workspace Clippy with `-D warnings`,
  `cargo test --workspace` (137 store tests plus all workspace/doc suites),
  and `cargo deny check` passed. Cargo-deny reports existing duplicate-crate
  and unmatched-license warnings; advisories, bans, licenses and sources pass.
- `sh scripts/gate-f3.sh` passed its focused selectors, `check-core.sh`, and
  process smokes.
- `sh scripts/gate-f5.sh --run` completed both focused gates and all
  `check-core.sh` checks/process smokes, printed the NOT DONE matrix above,
  and exited 1 intentionally because this branch does not implement the
  remaining F5 acceptance requirements.
- `sh scripts/test-gate-f5.sh`, `sh -n` for both F5 gate scripts,
  `sh scripts/gate-f5.sh --check-only`, and `git diff --check` passed.

Cargo used one build job, incremental compilation disabled, and the already
verified warm F4 target cache. Disk remained at least 6.4 GiB free, above the
5 GiB floor; the temporary worktree-local target symlink was removed. No
external extension, credential, network service, Docker or sibling branch was
used.
