# Allow the pinned runtime to read its own mappings

Status: minimal compatibility fix, native CI verification pending.

Native Ubuntu CI passed the fixed Landlock/seccomp enforcement probe, then failed launching pinned Claude 2.1.220 before authentication status. The earlier error deliberately withheld stdout/stderr. Startup diagnostics now expose only exit status, byte counts and fixed categories; provider output remains private.

Controlled tests used empty disposable profiles, no network, read-only root, no host mounts/capabilities and fixed version/auth-status commands. ARM64 and x86-emulated runtime tests passed with the existing resource ceilings; ARM64 also passed the exact seccomp policy. No evidence justified relaxing those limits or syscall restrictions.

Native ARM64 path-specific fault injection reproduced the failure: denying /proc/self/maps aborted the pinned Claude/Bun runtime. Allowing only that observed proc read while denying all other observed excluded proc/sys reads returned the exact pinned version and an independently logged-out authentication status. This is a measured startup dependency, not proof of an authenticated provider request.

The helper now grants ReadFile for /proc/<its-current-PID>/maps before replacing itself with the CLI. Exec preserves that PID. It grants no proc directory, environment, process-memory or other-process access. Descendants inherit access to the original process's mappings; their own distinct maps files remain denied. The fixed probe tests readable own mappings, denied own environ/mem, denied parent maps/environ and denied maps after fork/exec, alongside all earlier data/profile/network/IPC restrictions.

No filesystem root, credential location, seccomp rule, TCP policy or resource ceiling was broadened. Mac tests/clippy and full-workspace Linux ARM64 compilation/tests/clippy passed. The local LinuxKit kernel still lacks Landlock and correctly reports unavailable. Native Linux CI remains the decisive check for the complete vendor startup contract; real account/model behavior still requires a user's isolated login.
