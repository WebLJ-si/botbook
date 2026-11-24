# Read-only Node/OpenSSL startup configuration

The pinned Codex 0.146.0 npm launcher uses Node 22.23.5. Node reads its default OpenSSL configuration during startup. The helper now permits `ReadFile` for the exact `/etc/ssl/openssl.cnf` file when present. It grants no parent directory, other configuration file, write access or additional environment variable.

Evidence on 2026-11-24:

- Native Ubuntu CI run [45391641883](https://github.com/WebLJ-si/botbook/actions/runs/45391641883/job/138436612753) passed mandatory enforcement and Claude version/logged-out status. Codex `--version` failed with exit 13, zero stdout bytes and 204 stderr bytes. A complete sanitized trace recorded two denied proc-metadata reads and one denied system-configuration read.
- In a disposable native ARM Linux container with empty profile directories, no network, read-only root, no capabilities and the exact candidate seccomp/resource limits, `codex --version` succeeded with exit 0, 18 stdout bytes and no stderr. Injecting `EACCES` for only the `/etc/ssl/openssl.cnf` open reproduced exit 13, zero stdout bytes and 204 stderr bytes exactly. Previously tested proc-metadata denials did not prevent startup.
- The fixed probe checks configuration readability by opening it without copying its contents. Write-open, `/etc/ssl` enumeration and `/etc/passwd`/`/etc/group` access must remain denied. All earlier profile, memory, IPC, network and process restrictions remain.

Reference guidance: the offline Node.js API `cli.md` sections `--openssl-config=file` and `--openssl-shared-config`, plus `crypto.md` FIPS configuration, describe default configuration selection. Controlled tests used the actual pinned Node and Codex versions; they did not start login or a model request.

Native x86_64 CI [45443705905](https://github.com/WebLJ-si/botbook/actions/runs/45443705905/job/138621567037) now passes the final mandatory enforcement probe, Claude 2.1.220 version/logged-out status and Codex 0.146.0 version/logged-out status. This verifies the combined rule on that supported Linux host. Local Docker LinuxKit still lacks Landlock and correctly reports unavailable. No actual provider-account login or model response was tested. Raw provider diagnostics, trace paths and configuration contents are never printed or committed.
