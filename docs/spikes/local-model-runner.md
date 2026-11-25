# Local model runner feasibility spike

Date: 2026-11-25

## Status

Research only. No model was downloaded, no container was started, and no hardware enforcement was tested. Local model installation, GPU/device access, enforceable per-runner resource caps, and TrueNAS behavior remain **NOT DONE / COULD NOT TEST**.

## Official documentation checked

The pages below were checked on 2026-11-25. Docker's documentation is a rolling documentation set rather than a versioned manual; the listed minimum versions are the versions stated on the pages at the time of review. Ollama's documentation URLs point to the upstream `main` branch and do not identify a release version. Re-check these pages and pin product/image versions before implementation.

### Docker Model Runner (DMR)

- [Docker Model Runner overview](https://docs.docker.com/ai/model-runner/): supports Docker Desktop 4.40+ on macOS, 4.41+ on Windows, and Docker Engine. Inference engine support includes llama.cpp, vLLM, and Diffusers. Engine-only GPU support lists CPU, NVIDIA/CUDA, AMD/ROCm, and Vulkan. It states Linux inference engines run in a container, while macOS and Windows engines use platform sandboxes.
- [Get started with DMR](https://docs.docker.com/ai/model-runner/get-started/): Docker Engine package install commands are `sudo apt-get install docker-model-plugin` or `sudo dnf install docker-model-plugin`; Desktop enables DMR from Settings → AI. Runner setup/management uses `docker model install-runner`, and model acquisition uses `docker model pull <model>`.
- [Inference engines](https://docs.docker.com/ai/model-runner/inference-engines/): `docker model install-runner --backend vllm --gpu cuda` is the documented NVIDIA vLLM install example; docs specify Docker Desktop 4.54+ for Windows/WSL2 vLLM. GPU tuning examples include `docker model configure --hf_overrides '{"gpu_memory_utilization": 0.8}' ai/model` for vLLM and reduced context/GPU layers for llama.cpp. These are inference-engine tuning settings, not a general host-enforced GPU quota.
- [Docker Desktop resource settings](https://docs.docker.com/desktop/settings-and-maintenance/settings/): CPU, RAM, swap, and disk controls apply to the Docker Desktop Linux VM as a whole (not a per-model tenant quota).
- [DMR start-runner CLI reference](https://docs.docker.com/reference/cli/docker/model/start-runner/): documents `--gpu` and `--host` (default `127.0.0.1`) and TLS options. The overview states the Model Runner API has no authentication: any reachable client can pull/load/run models. For Docker Engine, DMR TCP support is enabled by default on port 12434 per get-started docs.

Commands above are documentation evidence only; none were executed. Enabling DMR, installing its plugin/runner, pulling models, or changing Docker settings requires operator-controlled host/engine mutation.

### Ollama

- [Ollama Docker documentation](https://github.com/ollama/ollama/blob/main/docs/docker.mdx) (upstream `main`, no release tag in the URL): CPU example is `docker run -d -v ollama:/root/.ollama -p 11434:11434 --name ollama ollama/ollama`. NVIDIA setup installs/configures NVIDIA Container Toolkit and starts with `--gpus=all`. AMD examples pass `/dev/kfd` and `/dev/dri`; Vulkan similarly exposes devices. These are broad examples and should not be copied as Botbook defaults.
- [Ollama GPU documentation](https://github.com/ollama/ollama/blob/main/docs/gpu.mdx): `CUDA_VISIBLE_DEVICES` can select NVIDIA GPUs (UUIDs are more reliable than numeric IDs); `GGML_VK_VISIBLE_DEVICES` can select Vulkan devices. Device selection is not a GPU memory quota.
- [Ollama FAQ](https://github.com/ollama/ollama/blob/main/docs/faq.mdx): Docker GPU use is supported on Linux or Windows/WSL2 with NVIDIA Container Toolkit, but GPU passthrough is unavailable in Docker Desktop for macOS.

Ollama container examples expose API port 11434 and a persistent model volume. The docs do not establish a general per-process GPU memory ceiling. Docker/cgroup CPU and memory limits can constrain a Linux container's CPU/RAM; GPU scheduling/memory accounting remains device/backend specific. Native installation is not a safe server-side installation primitive: it changes host state and grants the service access to an executable and model directory.

## Comparison

| Area | Docker Model Runner | Ollama container |
| --- | --- | --- |
| Installation surface | Docker Desktop toggle, or Docker Engine plugin/runner; model pulls through Docker CLI/API | Pinned `ollama/ollama` image and persistent volume; NVIDIA runtime setup requires host-level toolkit configuration |
| GPU selection | backend and `--gpu` selection; engine-specific controls such as llama.cpp GPU layers or vLLM utilization | NVIDIA `--gpus` device selection and `CUDA_VISIBLE_DEVICES`; AMD/Vulkan device mounts/visibility |
| CPU/RAM limits | Desktop controls whole VM; no per-model cap evidenced in reviewed docs | Linux container can use Docker CPU/RAM cgroup flags; host and engine compatibility still need verification |
| GPU cap | No generic hard quota evidenced; backend settings are tuning targets | No generic hard GPU memory quota evidenced; selecting a device grants access to its compute/memory pool |
| API boundary | Explicitly unauthenticated; any reachable client may pull/load/run | API auth/binding behavior needs separate version-specific validation; documented container example publishes 11434 |
| Platform caveat | Engine GPU matrix differs by platform; TrueNAS not specifically documented | Docker Desktop macOS GPU passthrough is unavailable; TrueNAS/FreeBSD support not established by these pages |

## Recommendation and required broker boundary

Neither product is safe to expose as a server-managed installer through the Botbook daemon. DMR's management surface requires Docker engine authority and its inference API is unauthenticated. A generic Docker socket proxy is not a safe substitute: even filtered container APIs are easy to widen into host-level execution. Ollama's native installation and GPU prerequisites mutate the host; its common GPU examples expose all NVIDIA GPUs or device nodes.

If pursued, run the model runtime on an operator-provisioned, dedicated Linux inference host or VM behind a narrow broker. Botbook should call only an authenticated, versioned broker API. The broker must implement a fixed allowlist of operations (status, approved-model install/pull, start/stop, bounded inference, revoke), validate signed/allowlisted model digests, enforce per-profile data roots, and refuse arbitrary commands, images, mounts, devices, environment variables, or ports. Keep the Docker socket and host credentials inside that separate broker boundary; do not mount the socket into Botbook or any model container. Isolate API reachability per profile and make revocation terminate work and invalidate credentials.

Use host-enforced cgroups/quotas for CPU, RAM, process count and disk on Linux; use a dedicated device assignment or hardware partition where available for stronger GPU isolation. Container `--gpus device=...`, `CUDA_VISIBLE_DEVICES`, vLLM `gpu_memory_utilization`, and llama.cpp layer counts are selection/tuning controls, not proof of a hard GPU cap. Apply explicit wall-time, concurrency, request/context, output, and storage limits at broker/runtime boundaries. Keep the feature default-off. A true installer can be considered only after the broker threat model, host provisioning and operator recovery path are reviewed and tested.

## Commands for a later operator-controlled validation

These are copied from the official docs and are **not approved for unattended server execution**. They are recorded to make the required host mutations explicit:

```sh
# Docker Engine package install (choose the host's supported package manager)
sudo apt-get install docker-model-plugin
# or
sudo dnf install docker-model-plugin

# DMR NVIDIA/vLLM engine installation
docker model install-runner --backend vllm --gpu cuda
docker model status

# Ollama NVIDIA toolkit host setup (official docs require toolkit installation/configuration)
sudo nvidia-ctk runtime configure --runtime=docker
sudo systemctl restart docker
docker run -d --gpus=all -v ollama:/root/.ollama -p 11434:11434 --name ollama ollama/ollama
```

Do not run these commands from the Botbook service or without explicit operator approval. Exact supported versions, image digests, GPU drivers, cgroup behavior, authentication/binding, revocation, resource enforcement, and TrueNAS compatibility remain prerequisites for any implementation.

## Test result

**COULD NOT TEST:** no model download, runner/container startup, GPU passthrough, CPU/RAM/GPU cap, broker, or TrueNAS test was performed. The Docker engine is unavailable in the current environment, and this research-only spike intentionally did not attempt recovery or start workloads. The documentation comparison is not evidence of safe runtime enforcement.

Repository verification: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed. `cargo deny check` passed (with existing duplicate/license warnings). `cargo test --workspace` could not complete: LLVM returned `IO failure on output stream: No space left on device (os error 28)` while emitting the API crate. An earlier retry of Clippy and cargo-deny hit the same filesystem condition; after removing only this worktree’s own generated `target` directory with `cargo clean` (341.3 MiB), Clippy and cargo-deny passed using the existing F2 build cache, while the full test build still ran out of space. No other caches or user data were removed. `git diff --check` passed.
