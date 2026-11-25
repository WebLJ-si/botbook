# F2 — Safe sibling-container runner design (PROPOSED; not implemented)

## Scope and current verdict

Botbook can run its own mock server container, but it does not orchestrate sibling bot containers. The existing [S4 spike](bot-containers.md) verified the base image only; there is no daemon Docker API access, `HOST_DATA_DIR` mapping, or remote execution service. The base [Compose file](../../compose.yaml) intentionally mounts no Docker socket, GPU, API keys, or desktop credential directories.

**Verdict: NOT DONE.** This document proposes constraints for a future optional runner. It is not a security proof, selected runtime, or implementation. The feature must remain off and unavailable until the acceptance tests below pass on the intended host.

## Why direct Docker access is unsafe

- A process with access to the rootful Docker daemon can ask it to create containers with arbitrary host bind mounts. Docker documents that a mounted host root can be changed from the container and warns that web services provisioning through the API must validate every parameter. Mounting `docker.sock` into Botbook therefore gives a task that compromises the daemon API broad host control, including access to host files and the organization’s profile/configuration data. [Docker Engine security](https://docs.docker.com/engine/security/)
- Using mTLS or SSH to reach a Docker daemon protects/authenticates the transport; it does not narrow the Docker API authority. Docker warns that a client holding daemon credentials can issue arbitrary daemon instructions and thereby obtain root access on the daemon host. [Protect access to the Docker daemon](https://docs.docker.com/engine/security/protect-access/)
- `--privileged`, added capabilities, host PID/network namespaces, devices, or broad writable bind mounts expand the task's host reach. They must not be used as a workaround for a sandbox feature that fails closed.
- `HOST_DATA_DIR` is a host path, not a tenant authorization boundary. Passing a user-selected path or the whole `/data` tree to a child container can expose other organizations, profiles, or service state.

## Runtime options

| Option | Assessment |
|---|---|
| Mount rootful `/var/run/docker.sock` into the daemon | **Reject.** It hands the Botbook daemon (and any code execution compromise in it) the Docker control API. |
| Expose a remote Docker API with TLS/mTLS | **Reject as an isolation fix.** TLS protects the channel but does not make daemon operations least-privilege; any client certificate trusted for the daemon remains highly privileged. |
| Add a narrow runner broker in front of Docker | **Candidate interface, not sufficient by itself.** The Botbook daemon would submit a fixed typed job request. The broker would choose a pinned image and enforce the full container policy, rejecting raw CLI arguments, Docker API payloads, arbitrary mounts, devices, network mode, capabilities, and image references. The broker must not share the daemon's secrets or writable data. If the broker itself controls a rootful daemon, its compromise is still a host-root boundary and must be isolated and assessed separately. |
| Dedicated rootless Docker daemon under a dedicated host account | **Candidate backend requiring host verification.** Docker rootless runs both daemon and containers without root privileges in a user namespace, reducing daemon/runtime impact. It still requires an available rootless setup and does not by itself prove task isolation, network policy, or safe data staging. The dedicated account must have no Botbook database, profile, credential, or general home-directory access. [Docker Rootless mode](https://docs.docker.com/engine/security/rootless/) |
| Separate VM/microVM runner | **Candidate for stronger host separation, not selected.** Requires a supported hypervisor/runtime on the target TrueNAS host and a maintained job protocol. Hardware and deployment support are unverified. |

## Required broker contract

- Off by default. Enabling it requires explicit administrator configuration and an explicit runner endpoint/identity. Missing prerequisites produce an unavailable status; never silently fall back to the host or weaken isolation.
- The daemon sends a typed, bounded request: organization/task IDs, a content-addressed input bundle, a fixed tool/image profile selected by an administrator, a deadline, and bounded resource requests. It cannot send Docker flags, arbitrary environment variables, image names, host paths, or socket addresses.
- A broker-issued lease binds the authorized organization, task, profile, image digest, and expiry. The broker rechecks authorization at launch, rejects replay/renewal after revocation, and can revoke an active lease by stopping only its exact workload. Revocation state survives broker restart; a task ID alone is never authority.
- The broker independently authenticates the caller and rechecks task authorization. It pins an administrator-approved image by digest; no task-driven image pull, build context, registry, entrypoint, command, or shell expansion.
- The child runs as a non-root UID with a read-only root filesystem, no-new-privileges, dropped capabilities, the runtime's default seccomp profile (or a narrower tested profile), no privileged mode, no devices, no host namespaces, no published ports, and no Docker socket. Apply hard CPU, memory, PID, disk/output, and wall-clock limits and terminate/reap the full job on timeout or cancellation. Docker documents controls such as read-only root filesystems, capability drops, PID/memory limits, and seccomp; these are defense-in-depth controls, not a claim that a container is a VM. [Container run options](https://docs.docker.com/reference/cli/docker/container/run), [seccomp](https://docs.docker.com/engine/security/seccomp/)
- Default network is disabled. If a task requires network, it needs a separate explicit policy with destination restrictions enforced outside untrusted task code; do not rely on a user-supplied proxy or environment variable.
- Input is staged into one per-job directory. Mount only the required input read-only and a separate empty output directory writable. Do not mount `/data`, organization/profile roots, home directories, general credential stores, runtime sockets, or arbitrary `HOST_DATA_DIR` paths. A profile's credentials are excluded by default. If that bot must use its own CLI profile, an explicit profile-bound grant may expose only that profile's isolated config read-only; treat the child as able to read and use those credentials. Never expose another profile or shared credentials. Resolve paths under a configured staging root, reject traversal and symlink escapes, and verify the resulting mounts in the runtime before starting the job. Docker bind mounts expose host paths, and nested mount behavior varies by engine/kernel, so the target host must be tested. [Bind mounts](https://docs.docker.com/engine/storage/bind-mounts/)
- Return only bounded output artifacts and fixed status/resource metadata. Treat output as untrusted; publish it through the existing content-addressed artifact path and explicit recipient grants. Never execute returned content on the server. Audit IDs, image digest, policy revision, result digest/size, and terminal status; do not log prompts, file contents, secrets, or environment values.

## Acceptance tests before enabling

1. Default-off status, explicit enablement, unavailable-runtime reporting, and no silent fallback.
2. Negative API tests prove callers cannot request arbitrary images/commands, host namespaces, capabilities, devices, published ports, `docker.sock`, or arbitrary source paths—even through encoded/traversal/symlink inputs.
3. Runtime inspection proves the actual launched job matches the immutable policy: pinned image digest, unprivileged identity, read-only root, no-new-privileges, dropped capabilities, no devices/socket/host namespaces/ports, bounded resources, and network disabled by default.
4. Adversarial job tests attempt to read another organization, profile/credential directories, host paths, and the runner socket; they must fail. Cross-organization artifact IDs must fail closed.
5. Timeout, output overflow, daemon restart, broker restart, cancellation, explicit lease revocation, and ambiguous start/stop failures leave no orphaned job or writable staging directory; cleanup is scoped to the exact lease/workload IDs and revoked leases cannot be replayed.
6. Input/output staging tests cover symlink swaps, parent traversal, nested mounts, read-only input, output limits, digest validation, and per-job cleanup.
7. A local integration fixture validates authorization, idempotency, audit redaction, bounded results, and disabled-by-default network policy. Native Linux CI and the intended TrueNAS OS/kernel must run the isolation tests before the feature can be called supported.

## Unverified prerequisites

- Current developer Docker Desktop reports LinuxKit 6.12.54 on linux/aarch64. The existing S3 probe found required Landlock ABI6 rules unusable; bubblewrap namespace/mount probes also failed, including the diagnostic seccomp-unconfined run. No privileged/SYS_ADMIN fallback was tested or accepted. This is a verified failure for that environment, not a verdict for every Linux host. See [sandbox-in-docker](sandbox-in-docker.md).
- Rootless Docker availability, daemon separation, nested mounts, exact cgroup enforcement, network isolation, and GPU device caps have not been tested on the destination TrueNAS machine.
- No GPU/local-model runner, `HOST_DATA_DIR` path map, runner broker, lease revocation implementation, or sibling-container cleanup implementation exists. Keep each as NOT VERIFIED/NOT DONE until an actual host test supplies evidence.

## Sources

- [Docker Engine security](https://docs.docker.com/engine/security/)
- [Protect access to the Docker daemon](https://docs.docker.com/engine/security/protect-access/)
- [Docker Rootless mode](https://docs.docker.com/engine/security/rootless/)
- [Docker container run options](https://docs.docker.com/reference/cli/docker/container/run)
- [Docker seccomp profiles](https://docs.docker.com/engine/security/seccomp/)
- [Docker bind mounts](https://docs.docker.com/engine/storage/bind-mounts/)
