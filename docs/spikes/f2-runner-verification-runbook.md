# F2 runner contract verification runbook

**Status: both branch-local code slices verified; F2 phase remains incomplete.** This records the checks for two separate worktrees and is not evidence that a runner is ready.

## Branch-local scope

Both worktrees are based on `d63611d` and independently track `origin/codex/f2-runner-lease-ledger`. Their uncommitted changes are not stacked together.

| Worktree / branch | Contains | Current verification |
| --- | --- | --- |
| `/private/tmp/botbook-f2-runner-attempt-scope` / `codex/f2-runner-attempt-scope` | v2 attempt-bound Ed25519 capability verifier, attempt-aware ledger checks, stale-attempt-after-recovery denial, redacted Debug, tests/docs | Verified and pushed as `07bcbf2`: focused selectors, fmt, workspace Clippy/tests, cargo deny passed; F2 gate exited 1 at the documented phase-gap report. |
| `/private/tmp/botbook-f2-runner-context` / `codex/f2-runner-context` | Internal worker-only attempt context and recovery guard, default-off static source checker/fixtures, F2 gate wiring and docs | Focused tests, fmt, workspace Clippy/tests, cargo deny and process smokes passed; `gate-f2.sh` exited 1 at its documented final phase-gap report. |

The runner-ledger migration040 is provisional on this branch base and collides with F4 (`040–049`) and F5 (`040-*`) migrations; renumber it after the reconciled F4/F5 schema during cross-phase integration. Do not apply sibling branch-local migration numbers together as-is.

The copies of `docs/PROGRESS.md`, `docs/QUESTIONS.md` and `docs/spikes/runner-lease-lifecycle.md` are branch-local and intentionally describe different code. Do not copy one branch's status into the other or infer that either contains the other's changes.

## Evidence boundary

At base commit `d63611d`, the reducer, capability verifier and metadata ledger had passed focused and workspace checks. The attempt-scope branch's v2 changes were subsequently verified and pushed as `07bcbf2`. The worker-context branch's focused tests and mandatory workspace checks have also passed; its phase gate still exits 1 for documented gaps.

These types and the SQLite ledger only validate/store metadata. They do not issue trusted capabilities, provide independent tenant authorization, launch or stop a workload, or enforce resource/network isolation. `attempt_id` is an internal execution identifier; it is not an authenticated principal. Neither the Ed25519 verifier nor a signed token creates a trust root. Keep the optional runner **NOT DONE / COULD NOT TEST**.

## Capacity and serialization guard

Before each Cargo command, **plan for at least 6 GiB free**; this is a safer estimate, not a guarantee. The hard stop is below **5 GiB free**: do not start or continue Cargo below that threshold. Also verify that no Cargo/rustc/test process is active in any worktree. Run only one Cargo job/worktree at a time and use only that worktree's own `target/`; never run parallel Cargo builds, share target directories, or delete/clean caches to make a run fit. The earlier 2026-11-26 read-only measurement found no targets in either worktree and 4,969,232 KiB free (about 4.74 GiB); the attempt-scope verification has since created its own target. Previously observed full Botbook targets were 3,832,692 KiB (about 3.66 GiB) and 5,591,480 KiB (about 5.33 GiB). Those are final directory sizes, not a guaranteed peak/free-space requirement. The 5 GiB threshold is only a stop guard, not proof a clean workspace build fits; **6 GiB is a safer planning estimate, still not a guarantee**, because exact transient/linker growth is unknown. Recheck space between worktrees and do not delete targets to make the next run fit.

## Attempt-scope branch verification

Completed for `codex/f2-runner-attempt-scope` and pushed as `07bcbf2`. Its focused selectors, mandatory workspace checks and F2 phase gate have completed; the gate's final nonzero result reports outstanding F2 requirements. The selector script and its fixture live in this separate context worktree, but the source root argument pointed at the attempt-scope worktree; this did not combine their code.

1. No-Cargo preflight and fake-Cargo fixture:
```sh
sh /private/tmp/botbook-f2-runner-context/scripts/gate-f2-runner-attempt-scope.sh --check-selectors /private/tmp/botbook-f2-runner-attempt-scope
sh /private/tmp/botbook-f2-runner-context/scripts/test-gate-f2-runner-attempt-scope.sh
```
2. Only after planning for at least 6 GiB free and confirming the hard 5 GiB stop is not crossed and no other Cargo process is active, run the focused selectors:
```sh
CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 sh /private/tmp/botbook-f2-runner-context/scripts/gate-f2-runner-attempt-scope.sh --run /private/tmp/botbook-f2-runner-attempt-scope
```
3. Then run every mandatory workspace check in the attempt-scope worktree:
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

The focused sub-gate runs six `botbook-core` selectors covering strict v2 claims, pinned-key signature/tamper verification, claim-by-claim tampering, redacted capability Debug, invalid times/signature encoding, and terminal replay. It runs eight `botbook-store` selectors covering durable replay, changed claims/JTI conflicts, live scope/actor revalidation, audited CAS transitions, expiry, audit rollback, stale attempt after recovery, and redacted ledger Debug. `--check-selectors` and its fake-Cargo fixture do not invoke Cargo.

## Worker-context branch and F2 phase gate

From `/private/tmp/botbook-f2-runner-context`, run static checks first:
```sh
sh scripts/check-f2-runner-default-off.sh --check
sh scripts/test-check-f2-runner-default-off.sh
sh scripts/gate-f2-runner-attempt-scope.sh --check-selectors /private/tmp/botbook-f2-runner-attempt-scope
sh scripts/test-gate-f2-runner-attempt-scope.sh
sh -n scripts/gate-f2.sh scripts/gate-f2-runner-attempt-scope.sh scripts/test-gate-f2-runner-attempt-scope.sh
```
Only after the same >=6 GiB planning check, >=5 GiB hard-stop check and no-active-Cargo check, run the mandatory checks in order:
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```
Only after those pass, run the branch's exact F2 phase gate:
```sh
sh scripts/gate-f2.sh
```

The F2 gate contains focused profile/session/usage/budget/route/lease/worker selectors, `check-core.sh`, process smokes and the quota-fallback smoke. It is expected to exit 1 at its final gap report while local-model/GPU installation, trustworthy provider expiry alerts and a safe optional runner remain unimplemented. That deliberate nonzero phase-gate result is not a pass; report it separately from successful required checks.

Worker-only focused selectors in this branch:
- `cargo test -p botbook-store worker_claim_attempt_is_internal_and_replaced_after_recovery`
- `cargo test -p botbook-daemon stale_worker_attempt_is_rejected_before_driver_call_after_restart`

The worker branch's attempt context proves only internal identity consistency and stale-context rejection. It does not issue or authorize a capability and does not cancel or stop an external workload.

## Remaining prerequisites

- Independently protected issuer/authorization authority and provisioned trust root, including rotation and revocation. A daemon-held signing key cannot preserve tenant authorization after daemon compromise.
- Narrow broker transport that revalidates authorization and policy; durable broker-side idempotency, JTI revocation and lease recovery.
- Workload start/status/stop, isolated input/output staging, digest/size checks, audit, cleanup and restart/ambiguous-start reconciliation.
- A coordinated authenticated cancellation lifecycle that revokes the exact persisted task+attempt lease and confirms broker cleanup.
- Enforced cgroup v2 CPU/RAM/PID and device policy, network-off behavior, native Linux broker/resource/network/cleanup smokes, and validation on the intended TrueNAS host.

Do not add daemon Docker-socket access, privileged mode, `SYS_ADMIN`, broad host mounts, or credential injection. Static guards and Rust metadata tests cannot establish host isolation, resource enforcement, revocation of a real workload, or F2 completion.
