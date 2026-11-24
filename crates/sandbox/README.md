# Linux CLI sandbox helper

Invocation (argv, never a shell command):

```text
botbook-sandbox --home ABS --config ABS --workspace ABS -- claude|codex ARGS...
botbook-sandbox --probe
```

The three directories must already exist, have no symlink components, and be the distinct `home`, `config`, and `workspace` siblings of one `DATA_DIR/organizations/<UUID>/profiles/<UUID>` directory. DATA_DIR must be outside runtime read directories. Only fixed `/usr/local/bin/claude`, `/usr/bin/claude`, `/usr/local/bin/codex`, or `/usr/bin/codex` executables are selected; PATH never chooses the driver. The parent owns CLI argument construction and authorization, including whether isolated authentication commands may run. The helper neither logs in by itself nor imports credentials.

The helper is a single-threaded executable. It closes inherited file descriptors above stderr, keeps the process group assigned by its parent, lowers hard resource limits, installs seccomp, requires fully enforced Landlock ABI6 filesystem/TCP/signal/abstract-socket rules and `no_new_privs`, then replaces itself with the selected CLI. There is no fallback. Any failed step exits without executing the CLI. The parent must supervise stdout/stderr, enforce its wall-clock/output budget, and kill and reap the whole process group on timeout/cancellation.

Read access is limited to runtime `/usr`, `/bin`, `/lib`, `/lib64`, dynamic-linker cache, selected TLS/DNS/locale files, random devices, and the helper's exact `/proc/<PID>/maps` file. The pinned Claude/Bun runtime needs its own mappings to start; the rule is bound before exec, which preserves the PID. It grants no `/proc` directory, environment or process-memory access, or unrelated process's mappings. Descendants inherit access to that original PID's mappings; their own mapping files remain denied. Only the selected profile directories and `/dev/null` are writable. The helper sanitizes environment variables, overrides profile paths, and sets TMPDIR to the selected workspace. It never grants DATA_DIR, organization database/key files, other profiles, or a shared `/tmp` tree.

Seccomp denies process-group/session changes, ptrace/process memory access, namespace/mount and kernel control operations, raw/packet/netlink sockets, and new UNIX sockets. It permits only anonymous, already-connected UNIX stream socket pairs with protocol zero and optional close-on-exec/nonblocking flags, which the pinned Codex runtime needs for local synchronization. Datagram and sequenced-packet pairs remain denied: datagram pairs can reconnect to external pathname sockets, which ABI6 cannot mediate. The fixed probe checks that stream pairs cannot disconnect/reconnect, send to an external pathname, or become listeners after naming themselves, including after shutdown and peer closure. Ordinary pipes work. Signal and abstract UNIX scoping are also required.

**Network limit:** TCP connect is allowed only to destination port 443; TCP bind is denied. Landlock ABI6 cannot restrict UDP destinations. UDP, including DNS, remains available; this is not a full network destination allowlist or exfiltration prevention. TLS port 443 is not restricted to model provider hosts. No probe sends requests to a provider.

Resource limits are CPU 120 seconds, virtual address space 16 GiB, file size 64 MiB, descriptors 256, processes 128 per UID, core dumps 0, and stack 16 MiB (or any smaller inherited soft/hard limit). NPROC is per UID and does not constrain privileged root; the helper refuses effective UID 0, including in probe mode. Run the daemon/helper as the configured unprivileged PUID, with container memory/PID/disk limits as an additional boundary. Provider CLI compatibility with these ceilings requires a real authorized smoke test.

`--probe` creates disposable synthetic profile/data files, runs a fixed self-test in a child, checks allowed profile reads/writes, denied sensitive/other-profile/symlink accesses, TCP allow/deny, bind denial, inherited exec policy, and process-group denial, and removes its fixture in the unrestricted parent. It executes no arbitrary user-selected command. Exit 0 means those checks actually passed. Exit 2 with `sandbox_unavailable` means required kernel/security support could not be installed. Other failures return 1. Non-Linux systems always fail closed.

LinuxKit on the current development machine has `CONFIG_SECURITY_LANDLOCK` unset. Actual enforcement cannot pass there; test on a native Linux kernel with Landlock ABI6+ (Linux 6.12+, built and enabled) and compatible seccomp policy. No privileged or seccomp-unconfined mode is required or recommended.
