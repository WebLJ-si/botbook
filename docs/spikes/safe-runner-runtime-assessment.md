# F2 safe runner runtime assessment

Date checked: 2026-11-25. Scope: official documentation review only; no host/runtime changes or isolation tests were performed.

## Evidence

- **Verified from Docker's current documentation:** the rootful Engine daemon requires root authority and can create host bind mounts with host-level access. Docker explicitly warns that an API-provisioning service must validate parameters because crafted requests can create arbitrary containers. A process allowed to use the rootful daemon API is therefore a host-control capability, not a narrow task-run permission. [Docker Engine security](https://docs.docker.com/engine/security/)
- **Verified from Docker's current documentation:** TLS/mTLS or SSH authenticates and protects the Engine connection but does not narrow a client's authority. Docker warns that a client holding trusted daemon credentials can issue arbitrary instructions and obtain root access on the daemon host. Do not give the Botbook daemon such credentials. [Protect access to the Docker daemon](https://docs.docker.com/engine/security/protect-access/)
- **Verified from Docker's current documentation:** Rootless mode runs both daemon and containers inside a user namespace, reducing the impact relative to a rootful daemon. It requires `newuidmap`/`newgidmap` and subordinate UID/GID ranges. Docker documents a per-user `systemctl --user` service; running Rootless Docker as a system-wide service is unsupported. Resource flags including CPU, memory and PID limits require cgroup v2 and systemd. **Inference:** a client with access to the rootless socket still controls that daemon's objects within the dedicated account's authority; rootless mode alone does not establish per-task filesystem, network, or profile isolation. [Rootless mode](https://docs.docker.com/engine/security/rootless/), [Rootless tips and resource limits](https://docs.docker.com/engine/security/rootless/tips/)
- **Verified from current TrueNAS SCALE documentation:** TrueNAS provides VM and container facilities; its docs describe VMs as full-OS isolation and containers as sharing the host kernel. VM availability depends on x86 virtualization support (Intel VT or AMD SVM) and reserves assigned RAM/zvol resources. These are platform capabilities, not evidence that this project's target machine/version is configured or suitable. [Virtualization and Apps configuration](https://www.truenas.com/docs/scale/gettingstarted/configure/vmandappconfigscale/), [Managing VMs](https://www.truenas.com/docs/scale/virtualmachines/managingvms/)

## Assessment

| Candidate | Assessment |
|---|---|
| Rootful Docker socket or rootful remote Engine API | **No-go.** The daemon receives host-root-equivalent container provisioning authority. mTLS/SSH changes transport authentication, not that authority. |
| Rootful Engine behind a narrow broker | **Unverified and high consequence.** A broker can validate a fixed job schema, but a broker compromise still crosses into rootful host control. It needs its own isolated identity and must be tested as a security boundary; it must not share Botbook's secrets or writable state. |
| Dedicated Rootless Docker account plus narrow broker | **Possible candidate, not selected.** It reduces daemon privilege, but the broker account/socket still controls all workloads in that rootless daemon. Target support for per-user systemd, subuid/subgid, cgroup v2/systemd resource controls, networking, filesystem staging and crash-safe revocation is unverified. Never mount its socket into the Botbook daemon. |
| Dedicated TrueNAS VM containing a narrow broker/runtime | **Best candidate for first host experiment, not approved or verified.** It adds an OS boundary, but support depends on the actual TrueNAS release, CPU virtualization, available memory/storage, network configuration, and safe data staging. Keep the Botbook daemon outside the VM's runtime control plane; grant only a typed authenticated task API, never VM/host admin or container socket credentials. |

## Recommendation and no-go criteria

Keep the runner **NOT DONE and default-off**. First identify the exact TrueNAS edition/release, CPU virtualization support, resource budget, and permitted network layout. Prefer evaluating a dedicated VM-hosted broker first; compare a dedicated rootless-Docker account only if its user-service and cgroup prerequisites are confirmed on that exact host. This is a test candidate, not a claim of sufficient isolation.

Do not implement or enable the runner if any of these hold: the daemon can access a rootful Docker/containerd/Podman socket or equivalent API credential; the broker accepts arbitrary runtime options, image/command/host path/device/namespace values; the broker shares Botbook profile/database/secret directories; profile access is not scoped to one task and one profile; revocation cannot stop the exact active workload durably; or kernel, cgroup, network, mount and resource behavior cannot be inspected and adversarially tested on the target host. No privileged/SYS_ADMIN or broad-mount fallback is acceptable.

Before any enablement, require the acceptance matrix in [safe-container-runner.md](safe-container-runner.md) to pass on native Linux CI and the intended TrueNAS host. Existing base-image/Compose smokes do not prove broker isolation. This report adds no implementation or local runtime validation.

## Limits

`TrueNAS` version and hardware are not specified. Official pages establish product options and Docker requirements, but not compatibility with this deployment. `systemd --user`, rootless subordinate IDs, cgroup v2, rootless network behavior, nested mount behavior, runtime socket separation, revocation after daemon/broker restart, and resource limits on the destination host are **COULD NOT TEST**.

## Local verification

- `cargo fmt --all -- --check`: passed in this worktree.
- `cargo deny check`: passed in this worktree (existing duplicate dependency and unmatched-license-allowance warnings were printed; advisories, bans, licenses, and sources reported OK).
- `cargo clippy --workspace --all-targets -- -D warnings`: **COULD NOT TEST** in this worktree; rustc could not create a temporary file because the shared filesystem had no space available.
- `cargo test --workspace`: **COULD NOT TEST** in this worktree because the filesystem remained full; a shared-target retry from the parallel smoke task also encountered ENOSPC. The primary worktree's full test suite passed on identical source commit `e902905` before this docs-only assessment was added (128 store tests and all other workspace/doc tests). No Rust code changed in this assessment branch.
