# F2 safe runner — existing profile boundary assessment

## Verified in repository source

- `crates/store/src/profiles.rs:247-264,329-345` creates profile paths from the profile UUID beneath the organization store's `profiles/` directory. On Unix, `crates/store/src/lib.rs:56-68` creates each directory as mode `0700`. No API-supplied filesystem path is accepted by profile path materialization.
- Profile identity/ownership is enforced separately from path uniqueness. `crates/store/src/profiles.rs:86-94,273-280` requires the profile owner for personal CLI paths; `authorize_profile_use` at lines 42-48 rejects paid-profile use by a different user. `codex_and_claude_profiles_have_isolated_paths_and_owner_scope` at lines 682-737 verifies four profile path sets differ and a second admin cannot obtain another user's CLI path set.
- A task's profile comes from its durable binding (`task_profile_paths`, `crates/store/src/profiles.rs:282-285`); fallback candidates are constrained to the frozen route snapshot, running task and current user authorization (`route_profile_for_task`, lines 286-318). This is server-side authorization evidence, not a broker credential.
- `botbook-sandbox::ProfilePaths::validate` requires canonical, nonsymlink `home`, `config`, and `workspace` siblings under one organization/profile UUID and rejects malformed/traversal paths (`crates/sandbox/src/lib.rs:46-112`). Store and sandbox tests cover profile-path symlinks and non-profile/traversal paths (`crates/store/src/profiles.rs:738-752`; `crates/sandbox/src/lib.rs:193-234`).
- The existing Linux helper grants filesystem access only to the selected profile's home/config/workspace plus narrowly selected runtime files (`crates/sandbox/src/linux.rs:255-285`; `crates/sandbox/README.md:10-16`). Its fixed probe uses synthetic data and attempts to read a synthetic other-profile sentinel and DATA_DIR-root sentinel (`crates/sandbox/src/linux.rs:458-485,646-687`). This tests the CLI process sandbox only.
- `CliRunner::check_paths` requires canonical, private directories beneath DATA_DIR, rejects overlap, and validates the helper (`crates/drivers/src/cli_runner.rs:140-192`). The CLI environment is cleared, then the selected profile's config is assigned to `XDG_CONFIG_HOME` and exactly one of `CLAUDE_CONFIG_DIR` or `CODEX_HOME` (`lines 642-678`). The smoke setup uses isolated synthetic profile directories and an environment that omits inherited credentials (`scripts/smoke-isolated-clis.py:147-153,223-238`).

## What a sibling container would expose

- **Inference from the verified mount model:** if a broker bind-mounts the selected profile's `config` directory into a child, read-only prevents modification through that mount but does not hide file contents from the child. CLI login/session material stored there must be treated as readable and usable by that child. This is the selected profile's credential exposure, not cross-profile isolation.
- The existing helper's policy makes all three selected directories readable/writable for its child. A container runner should not bind-mount `home`, `workspace`, an organization store, or a whole `DATA_DIR` merely to reproduce that policy. Stage task input/output into separate per-job directories; give the child only the profile-specific config it actually needs, under an explicit profile-bound grant.
- The store and helper reject path symlinks/canonical-path escapes at their own boundaries, but no current test verifies the engine's resolved bind mounts, mount propagation/nesting behavior, host UID mapping, or whether the broker can be reached from a job.

## Required container-specific checks before enablement

1. The daemon cannot open or address the broker's engine socket; the broker accepts only a typed, bounded request and maps an authorized task to exactly one profile and immutable policy.
2. A child for profile A can read only A's granted config when enabled, cannot write it, and cannot read profile B, another organization, host files, DATA_DIR/key/database sentinels, or broker/runtime sockets. With the profile grant off, it cannot read CLI credentials at all.
3. A task cannot choose host source paths, mount flags, image/entrypoint/command, devices, namespaces, capabilities, ports or runtime sockets. Runtime inspection confirms actual mounts and policy, including symlink-swap and nested-mount cases.
4. The broker rechecks current task/profile ownership and revocation at launch; revoking a lease stops only its exact active child and remains effective after broker restart. The daemon cannot use another caller's profile lease.
5. Test on the selected native Linux/TrueNAS host. Current repository evidence does **not** establish Docker/container isolation; the fixed Landlock probe and mock CLIs are not substitutes for these tests.

## Verdict

Verified: isolated per-profile filesystem paths, owner-scoped access, CLI environment selection, and a fail-closed subprocess sandbox policy are implemented/tested in their stated scope. **NOT DONE:** sibling-container launch, broker API/socket boundary, profile-mount policy, container lease revocation, and container resource/network enforcement. **COULD NOT TEST:** cross-profile isolation and revocation inside a real child container and on the target host, because no broker/runtime has been selected or implemented. Keep the module default-off and do not grant the daemon engine-socket access.

## Audit verification record

- `git diff --check` passed. `cargo deny check` passed (`advisories ok, bans ok, licenses ok, sources ok`). This report changes no Rust code.
- The targeted command `cargo test -p botbook-store codex_and_claude_profiles_have_isolated_paths_and_owner_scope` was COULD NOT TEST in this worktree: the linker failed with `No space left on device` (118 MiB free at start). Retrying via the primary worktree's shared `CARGO_TARGET_DIR` also failed creating an rmeta temp directory with `No space left on device`; no targeted test executed here. The parent confirmed the primary worktree's full workspace test passed on unchanged source commit `e902905`; that is separate-worktree evidence, not a local run of this report branch. No container-specific smoke was available to run.
