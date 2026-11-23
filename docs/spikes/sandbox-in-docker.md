# S3 — Linux sandbox (FAILED on tested Docker Desktop)

Environment: Docker 29.0.1, linux/aarch64, LinuxKit 6.12.54. Docker Desktop started successfully with `docker desktop start --timeout 30`; no additional capabilities or privileged mode added.

Commands:
- `sh spikes/linux-sandbox/probe.sh` (build + baseline probes, exit 1).
- `sh spikes/linux-sandbox/probe.sh --diagnose-unconfined` (controlled diagnostics only, exit 1).
- Probe image runs as UID/GID 65532, with `--network none`, no host mounts or credentials.

Landlock 0.4.8 probe requests ABI6 filesystem rules, ABI4 TCP rules and signal/abstract-socket scoping, with HardRequirement/FullyEnforced checks. Default seccomp result: `LANDLOCK_FAILED: fully incompatible access-rights ... IoctlDev`. No filesystem/network success verdict emitted. The same request fails even with seccomp disabled. This does not identify the exact kernel configuration cause; it proves this required policy is unusable here.

Bubblewrap (Debian package): `bwrap --unshare-user --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev -- /bin/true` under default seccomp fails: `No permissions to create new namespace`. With `--security-opt seccomp=unconfined`, it progresses to `Can't mount proc on /newroot/proc: Operation not permitted`.

Verdict: FAILED for the required in-container isolation on this environment. Diagnostic seccomp removal disables a broad syscall boundary and still does not pass; it is rejected as a runtime setting. No SYS_ADMIN/privileged experiment attempted. Docker boundary alone is not claimed as the per-agent sandbox.

The standalone probe has a pinned Cargo.lock, Rust fmt/clippy checks inside its build, and dependency license/advisory checks. It is a controlled test, not production execution code. Re-run on the intended TrueNAS kernel; do not infer this result applies to every Linux host. Real CLI execution remains fail-closed; independent F1 work continues.
