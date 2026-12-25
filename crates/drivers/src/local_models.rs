//! Opt-in, loopback-only local model lifecycle manager (install, start, stop/unload on demand).
//! Off by default unless `BOTBOOK_LOCAL_MODEL_ORIGIN` is explicitly set to a canonical loopback origin.
use botbook_core::log::{Level, emit};
use botbook_core::{
    Error, Result,
    endpoint::{
        EndpointSource, LOCAL_MODEL_PRESETS, LocalModelItemStatus, LocalModelPreset,
        LocalModelsStatus, validate_endpoint,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, Default, Serialize)]
pub struct PullProgress {
    pub model_tag: String,
    pub pulling: bool,
    pub percent: u8,
    pub status: String,
    pub completed_mb: u64,
    pub total_mb: u64,
    pub error: Option<String>,
}

fn pull_tracker() -> &'static Mutex<HashMap<String, PullProgress>> {
    static TRACKER: OnceLock<Mutex<HashMap<String, PullProgress>>> = OnceLock::new();
    TRACKER.get_or_init(|| Mutex::new(HashMap::new()))
}

fn update_pull(key: &str, f: impl FnOnce(&mut PullProgress)) {
    if let Ok(mut map) = pull_tracker().lock() {
        let entry = map.entry(key.to_owned()).or_default();
        f(entry);
    }
}

fn get_pull(key: &str) -> PullProgress {
    pull_tracker()
        .lock()
        .ok()
        .and_then(|m| m.get(key).cloned())
        .unwrap_or_default()
}

pub fn active_pulls() -> Vec<PullProgress> {
    pull_tracker()
        .lock()
        .ok()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SystemMetrics {
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: u8,
    pub cpu_cores: u16,
    pub cpu_load_1m: f32,
    pub cpu_freq_ghz: Option<f32>,
    /// Busy share of all cores since the previous reading.
    pub cpu_percent: Option<u8>,
    pub temp_c: Option<f32>,
    pub vram_used_gb: Option<f32>,
    pub vram_total_gb: Option<f32>,
    pub ollama_gpu_active: bool,
    pub ollama_gpu_mode: String,
    pub limits_status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OllamaRuntimeStatus {
    pub state: String,
    pub progress_percent: u8,
    pub message: String,
    pub logs: String,
    pub gpu_detected: bool,
    pub gpu_vendor: String,
    pub gpu_summary: String,
    pub metrics: SystemMetrics,
}

const ENV_ORIGIN: &str = "BOTBOOK_LOCAL_MODEL_ORIGIN";
const ENV_DATA_DIR: &str = "DATA_DIR";
const ENV_HOST_DATA_DIR: &str = "BOTBOOK_HOST_DATA_DIR";
const DEFAULT_DATA_DIR: &str = "/data";
const DEFAULT_KEEP_ALIVE: &str = "5m";
const OLLAMA_IMAGE: &str = "ollama/ollama:latest";
const OLLAMA_ROCM_IMAGE: &str = "ollama/ollama:rocm";
const OLLAMA_NAME: &str = "botbook-ollama";
const K8S_TOKEN_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/token";
const K8S_CA_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/ca.crt";
const K8S_NS_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/namespace";

fn utc_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if mo <= 2 { y + 1 } else { y };
    format!("[{yr:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02} UTC]")
}

fn has_k8s_node_gpu(resource_key: &str) -> bool {
    let Some((http, base, _, token)) = k8s_client() else {
        return false;
    };
    let Ok(resp) = http
        .get(format!("{base}/api/v1/nodes"))
        .bearer_auth(&token)
        .send()
    else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(val) = resp.json::<Value>() else {
        return false;
    };
    val.pointer("/items")
        .and_then(Value::as_array)
        .is_some_and(|nodes| {
            nodes.iter().any(|n| {
                n.pointer(&format!(
                    "/status/allocatable/{}",
                    resource_key.replace('/', "~1")
                ))
                .and_then(Value::as_str)
                .and_then(|v| v.parse::<u64>().ok())
                .is_some_and(|cnt| cnt > 0)
            })
        })
}

/// `gfx_target_version` of every AMD compute node the kernel driver exposes (CPU nodes report 0).
fn amd_gfx_targets() -> Vec<u32> {
    std::fs::read_dir("/sys/class/kfd/kfd/topology/nodes")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|node| std::fs::read_to_string(node.path().join("properties")).ok())
        .filter_map(|properties| parse_gfx_target(&properties))
        .collect()
}

fn parse_gfx_target(properties: &str) -> Option<u32> {
    properties
        .lines()
        .find_map(|line| line.strip_prefix("gfx_target_version "))
        .and_then(|value| value.trim().parse().ok())
        .filter(|version| *version > 0)
}

/// 100302 is `gfx1032`.
fn gfx_name(version: u32) -> String {
    format!(
        "gfx{}{:x}{:x}",
        version / 10_000,
        version / 100 % 100,
        version % 100
    )
}

/// ROCm ships no kernels for the smaller RDNA2 chips (e.g. RX 6600, gfx1032), so Ollama silently
/// runs on the CPU. Ollama's GPU guide runs them as gfx1030 through this override.
/// shortcut: one GPU of the 10.3.x family only; mixed-GPU hosts need per-device variables.
fn hsa_override(targets: &[u32]) -> Option<&'static str> {
    match targets {
        [100_301..=100_399] => Some("10.3.0"),
        _ => None,
    }
}

/// ROCm dropped everything older than gfx900 (e.g. RX 470-590, gfx803). Those cards work through
/// Ollama's Vulkan backend, which ships in the default image and not in the `:rocm` one.
fn needs_vulkan(targets: &[u32]) -> bool {
    !targets.is_empty() && targets.iter().all(|version| *version < 90_000)
}

fn amd_image(targets: &[u32]) -> &'static str {
    if needs_vulkan(targets) {
        OLLAMA_IMAGE
    } else {
        OLLAMA_ROCM_IMAGE
    }
}

fn detect_gpu() -> (bool, String, String) {
    let has_kfd = std::path::Path::new("/dev/kfd").exists();
    let has_dri = std::path::Path::new("/dev/dri").exists();
    let has_nvidia = std::path::Path::new("/dev/nvidia0").exists()
        || std::path::Path::new("/dev/nvidiactl").exists();

    let mut sysfs_amd = false;
    let mut sysfs_nvidia = false;
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let vendor_path = entry.path().join("device/vendor");
            if let Ok(v) = std::fs::read_to_string(vendor_path) {
                let vt = v.trim().to_ascii_lowercase();
                if vt == "0x1002" {
                    sysfs_amd = true;
                } else if vt == "0x10de" {
                    sysfs_nvidia = true;
                }
            }
        }
    }

    if has_kfd || sysfs_amd {
        let dev_desc = if has_kfd && has_dri {
            "/dev/kfd + /dev/dri"
        } else if has_dri {
            "/dev/dri"
        } else {
            "DRM"
        };
        let targets = amd_gfx_targets();
        let mut chips = targets.iter().map(|v| gfx_name(*v)).collect::<Vec<_>>();
        if let Some(value) = hsa_override(&targets) {
            chips.push(format!("HSA_OVERRIDE_GFX_VERSION={value}"));
        }
        let backend = if needs_vulkan(&targets) {
            "Vulkan"
        } else {
            "ROCm"
        };
        let chips = if chips.is_empty() {
            "čip neznan".to_owned()
        } else {
            chips.join(", ")
        };
        return (
            true,
            "amd".to_owned(),
            format!("AMD GPU zaznan ({dev_desc} · {backend} · {chips})"),
        );
    }
    if has_nvidia || sysfs_nvidia {
        return (
            true,
            "nvidia".to_owned(),
            "NVIDIA GPU zaznan (/dev/nvidia · CUDA)".to_owned(),
        );
    }
    if is_k8s_environment() {
        if has_k8s_node_gpu("amd.com/gpu") {
            return (
                true,
                "amd".to_owned(),
                "AMD GPU zaznan (k3s amd.com/gpu)".to_owned(),
            );
        }
        if has_k8s_node_gpu("nvidia.com/gpu") {
            return (
                true,
                "nvidia".to_owned(),
                "NVIDIA GPU zaznan (k3s nvidia.com/gpu)".to_owned(),
            );
        }
    }
    if has_dri {
        return (
            true,
            "amd".to_owned(),
            "GPU naprava zaznana (/dev/dri — omogoči AMD ROCm ali preveri /dev/kfd)".to_owned(),
        );
    }
    (
        false,
        "none".to_owned(),
        "GPU ni zaznan v kontejnerju (CPU način; za AMD deli /dev/dri in /dev/kfd)".to_owned(),
    )
}

fn collect_system_metrics(
    gpu_detected: bool,
    gpu_vendor: &str,
    ollama_running: bool,
    deployment_uses_gpu: bool,
) -> SystemMetrics {
    let mut m = SystemMetrics {
        cpu_cores: std::thread::available_parallelism()
            .map(|n| n.get() as u16)
            .unwrap_or(1),
        ..SystemMetrics::default()
    };

    // 1. RAM from /proc/meminfo (Linux/TrueNAS)
    if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
        let mut total_kb: u64 = 0;
        let mut avail_kb: u64 = 0;
        for line in meminfo.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                avail_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
            }
        }
        if total_kb > 0 {
            let used_kb = total_kb.saturating_sub(avail_kb);
            m.ram_total_gb = ((total_kb as f32 / 1_048_576.0) * 10.0).round() / 10.0;
            m.ram_used_gb = ((used_kb as f32 / 1_048_576.0) * 10.0).round() / 10.0;
            m.ram_percent = ((used_kb.saturating_mul(100)) / total_kb).min(100) as u8;
        }
    }

    m.cpu_percent = cpu_percent();

    // 2. CPU 1-min load from /proc/loadavg + frequency from /proc/cpuinfo
    if let Ok(loadavg) = std::fs::read_to_string("/proc/loadavg")
        && let Some(first) = loadavg.split_whitespace().next()
        && let Ok(val) = first.parse::<f32>()
    {
        m.cpu_load_1m = (val * 100.0).round() / 100.0;
    }
    if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
        let mut sum_mhz = 0.0f32;
        let mut cnt = 0u32;
        for line in cpuinfo.lines() {
            if line.starts_with("cpu MHz")
                && let Some((_, rhs)) = line.split_once(':')
                && let Ok(mhz) = rhs.trim().parse::<f32>()
            {
                sum_mhz += mhz;
                cnt += 1;
            }
        }
        if cnt > 0 {
            m.cpu_freq_ghz = Some(((sum_mhz / cnt as f32 / 1000.0) * 100.0).round() / 100.0);
        }
    }

    // 3. Temperature from /sys/class/thermal & /sys/class/hwmon
    let mut max_temp_c: Option<f32> = None;
    for dir in ["/sys/class/thermal", "/sys/class/hwmon"] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let candidates = [p.join("temp"), p.join("temp1_input"), p.join("temp2_input")];
                for c in candidates {
                    if let Ok(raw) = std::fs::read_to_string(&c)
                        && let Ok(milli) = raw.trim().parse::<f32>()
                    {
                        let deg = if milli > 1000.0 {
                            milli / 1000.0
                        } else {
                            milli
                        };
                        if (15.0..=120.0).contains(&deg) {
                            max_temp_c = Some(max_temp_c.map_or(deg, |prev| prev.max(deg)));
                        }
                    }
                }
            }
        }
    }
    m.temp_c = max_temp_c.map(|t| (t * 10.0).round() / 10.0);

    // 4. AMD DRM sysfs VRAM (when shared into container)
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let dev = entry.path().join("device");
            let total_b = std::fs::read_to_string(dev.join("mem_info_vram_total"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok());
            let used_b = std::fs::read_to_string(dev.join("mem_info_vram_used"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok());
            if let Some(tb) = total_b
                && tb > 0
            {
                m.vram_total_gb = Some(((tb as f32 / 1_073_741_824.0) * 10.0).round() / 10.0);
                if let Some(ub) = used_b {
                    m.vram_used_gb = Some(((ub as f32 / 1_073_741_824.0) * 10.0).round() / 10.0);
                }
                break;
            }
        }
    }

    // 5. Check live Ollama /api/ps VRAM usage if running
    let mut ps_vram_pct: Option<u8> = None;
    // Vulkan can count mapped system RAM as GPU memory, so "100%" may not fit on the card.
    let mut exceeds_vram = false;
    if ollama_running
        && let Some(origin) = resolve_managed_ollama_origin_blocking()
        && let Ok(client) = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
        && let Ok(resp) = client.get(format!("{origin}/api/ps")).send()
        && resp.status().is_success()
        && let Ok(val) = resp.json::<Value>()
        && let Some(models) = val.get("models").and_then(Value::as_array)
    {
        let mut total_size: u64 = 0;
        let mut total_vram: u64 = 0;
        for item in models {
            total_size =
                total_size.saturating_add(item.get("size").and_then(Value::as_u64).unwrap_or(0));
            total_vram = total_vram
                .saturating_add(item.get("size_vram").and_then(Value::as_u64).unwrap_or(0));
        }
        if total_vram > 0 && m.vram_used_gb.is_none() {
            m.vram_used_gb = Some(((total_vram as f32 / 1_073_741_824.0) * 10.0).round() / 10.0);
        }
        exceeds_vram = m
            .vram_total_gb
            .is_some_and(|card| total_vram as f64 > f64::from(card) * 1_073_741_824.0);
        if let Some(pct) = total_vram.saturating_mul(100).checked_div(total_size) {
            ps_vram_pct = Some(pct.min(100) as u8);
        }
    }

    m.ollama_gpu_active =
        ollama_running && (deployment_uses_gpu || ps_vram_pct.is_some_and(|p| p > 0));
    m.ollama_gpu_mode = if !ollama_running {
        "Ollama strežnik ustavljen".to_owned()
    } else if let Some(vp) = ps_vram_pct {
        if exceeds_vram {
            format!(
                "GPU aktiven ({}) · model je večji od VRAM, del je v sistemskem RAM",
                gpu_vendor.to_uppercase()
            )
        } else if vp >= 95 {
            format!("GPU aktiven ({} · 100% v VRAM)", gpu_vendor.to_uppercase())
        } else if vp > 0 {
            format!("Hibridni GPU + RAM ({vp}% VRAM / {}% RAM)", 100 - vp)
        } else {
            "CPU način (0% v VRAM)".to_owned()
        }
    } else if deployment_uses_gpu {
        format!(
            "Seja zagnana z GPU ({}) · čaka model",
            if gpu_vendor == "amd" {
                "AMD"
            } else {
                "NVIDIA CUDA"
            }
        )
    } else {
        "Seja zagnana brez GPU (CPU način)".to_owned()
    };

    // 6. Throttling / limits check
    let mut warnings = Vec::new();
    if m.temp_c.is_some_and(|t| t >= 85.0) {
        warnings.push("Visoka temperatura (>85 °C — možen thermal throttling)");
    }
    if m.ram_percent >= 90 {
        warnings.push("Visoka zasedenost RAM (>90%)");
    }
    if m.cpu_cores > 0 && m.cpu_load_1m > (m.cpu_cores as f32 * 1.5) {
        warnings.push("Visoka obremenitev CPU");
    }
    if ollama_running && !m.ollama_gpu_active && gpu_detected {
        warnings.push("GPU je na voljo, vendar seja teče na CPU — vklopi GPU");
    }
    m.limits_status = if warnings.is_empty() {
        "Brez omejitev".to_owned()
    } else {
        warnings.join(" · ")
    };

    m
}

fn is_k8s_environment() -> bool {
    Path::new(K8S_TOKEN_PATH).is_file() && Path::new(K8S_NS_PATH).is_file()
}

#[derive(Deserialize)]
struct OllamaTags {
    #[serde(default)]
    models: Vec<OllamaModelRef>,
}

#[derive(Deserialize)]
struct OllamaModelRef {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
}

fn k8s_resolve_ollama_origin_blocking() -> Option<String> {
    let (http, base, ns, token) = k8s_client()?;
    // 1. Prefer the live Running Pod IP directly (works even if botbook has hostNetwork:true where
    //    CoreDNS *.svc.cluster.local fails to resolve!).
    if let Ok(resp) = http
        .get(format!(
            "{base}/api/v1/namespaces/{ns}/pods?labelSelector=app.botbook.io/ollama=true"
        ))
        .bearer_auth(&token)
        .send()
        && resp.status().is_success()
        && let Ok(pods) = resp.json::<Value>()
        && let Some(items) = pods.pointer("/items").and_then(Value::as_array)
    {
        for pod in items {
            let phase = pod.pointer("/status/phase").and_then(Value::as_str);
            let pod_ip = pod
                .pointer("/status/podIP")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|ip| !ip.is_empty());
            if phase == Some("Running")
                && let Some(ip) = pod_ip
            {
                let formatted = if ip.contains(':') {
                    format!("http://[{ip}]:11434")
                } else {
                    format!("http://{ip}:11434")
                };
                return Some(formatted);
            }
        }
    }
    // 2. Fallback to the ClusterIP of the botbook-ollama Service
    if let Ok(resp) = http
        .get(format!(
            "{base}/api/v1/namespaces/{ns}/services/{OLLAMA_NAME}"
        ))
        .bearer_auth(&token)
        .send()
        && resp.status().is_success()
        && let Ok(svc) = resp.json::<Value>()
        && let Some(cip) = svc
            .pointer("/spec/clusterIP")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|ip| !ip.is_empty() && *ip != "None")
    {
        let formatted = if cip.contains(':') {
            format!("http://[{cip}]:11434")
        } else {
            format!("http://{cip}:11434")
        };
        return Some(formatted);
    }
    // 3. Final fallback to cluster DNS FQDN
    Some(format!("http://{OLLAMA_NAME}.{ns}.svc.cluster.local:11434"))
}

/// Returns the live origin of the Botbook-managed Ollama pod/container when running in k3s
/// (using direct Pod IP or Service ClusterIP so `OpenAiEndpoint` can reach Ollama from inside the
/// `botbook` pod even when the saved endpoint config is `http://127.0.0.1:11434`).
pub fn resolve_managed_ollama_origin_blocking() -> Option<String> {
    if crate::desktop_containers::is_enabled() && is_k8s_environment() {
        return k8s_resolve_ollama_origin_blocking();
    }
    None
}

async fn resolve_origin() -> Option<String> {
    if crate::desktop_containers::is_enabled() && is_k8s_environment() {
        return tokio::task::spawn_blocking(k8s_resolve_ollama_origin_blocking)
            .await
            .ok()
            .flatten()
            .or_else(|| Some(format!("http://{OLLAMA_NAME}:11434")));
    }
    if let Ok(raw) = std::env::var(ENV_ORIGIN) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return validate_endpoint(trimmed, "probe", EndpointSource::Local, None, false, true)
                .ok();
        }
    }
    if crate::desktop_containers::is_enabled() {
        return Some("http://127.0.0.1:11434".to_owned());
    }
    None
}

fn ollama_host_storage() -> Result<String> {
    let data_dir = std::env::var(ENV_DATA_DIR)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_DATA_DIR.to_owned());
    let local_dir = format!("{}/models/ollama", data_dir.trim_end_matches('/'));
    std::fs::create_dir_all(&local_dir).map_err(|_| Error::DriverUnavailable)?;
    let host_base = std::env::var(ENV_HOST_DATA_DIR)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(data_dir);
    let trimmed = host_base.trim().trim_end_matches('/');
    if !trimmed.starts_with('/') {
        return Err(Error::InvalidInput);
    }
    Ok(format!("{trimmed}/models/ollama"))
}

fn k8s_client() -> Option<(reqwest::blocking::Client, String, String, String)> {
    let token = std::fs::read_to_string(K8S_TOKEN_PATH)
        .ok()?
        .trim()
        .to_owned();
    let namespace = std::fs::read_to_string(K8S_NS_PATH).ok()?.trim().to_owned();
    let ca_pem = std::fs::read(K8S_CA_PATH).ok()?;
    let cert = reqwest::Certificate::from_pem(&ca_pem).ok()?;
    let http = reqwest::blocking::Client::builder()
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(15))
        .no_proxy()
        .build()
        .ok()?;
    let host = std::env::var("KUBERNETES_SERVICE_HOST")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "kubernetes.default.svc".to_owned());
    let port = std::env::var("KUBERNETES_SERVICE_PORT")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "443".to_owned());
    let base = if host.contains(':') {
        format!("https://[{host}]:{port}")
    } else {
        format!("https://{host}:{port}")
    };
    Some((http, base, namespace, token))
}

/// Provisions or starts the self-managed Ollama runtime under `/data/models/ollama`.
/// When `use_gpu` is true, requests 1 GPU (NVIDIA or AMD); Ollama automatically performs
/// hybrid VRAM + system RAM partial layer offloading if the model exceeds available VRAM.
pub fn start_runtime(use_gpu: bool, gpu_vendor: &str) -> Result<()> {
    if !crate::desktop_containers::is_enabled() {
        return Err(Error::DriverUnavailable);
    }
    let host_mount = ollama_host_storage()?;
    if is_k8s_environment() {
        let (http, base, ns, token) = k8s_client().ok_or(Error::DriverUnavailable)?;
        let is_amd = use_gpu && gpu_vendor.eq_ignore_ascii_case("amd");
        let is_nvidia = use_gpu && !is_amd;
        let targets = amd_gfx_targets();
        let image = if is_amd {
            amd_image(&targets)
        } else {
            OLLAMA_IMAGE
        };
        let mut limits = serde_json::Map::new();
        let mut volume_mounts =
            vec![json!({ "name": "models-data", "mountPath": "/root/.ollama" })];
        let mut volumes = vec![json!({
            "name": "models-data",
            "hostPath": { "path": host_mount, "type": "DirectoryOrCreate" }
        })];
        let mut sec_ctx = json!({ "allowPrivilegeEscalation": false });

        if is_nvidia {
            limits.insert("nvidia.com/gpu".to_owned(), json!("1"));
        } else if is_amd {
            if has_k8s_node_gpu("amd.com/gpu") {
                limits.insert("amd.com/gpu".to_owned(), json!("1"));
            } else {
                // TrueNAS SCALE shares AMD GPUs via /dev/kfd + /dev/dri without ROCm k8s plugin.
                volume_mounts.push(json!({ "name": "dev-kfd", "mountPath": "/dev/kfd" }));
                volume_mounts.push(json!({ "name": "dev-dri", "mountPath": "/dev/dri" }));
                volumes.push(json!({
                    "name": "dev-kfd",
                    "hostPath": { "path": "/dev/kfd", "type": "CharDevice" }
                }));
                volumes.push(json!({
                    "name": "dev-dri",
                    "hostPath": { "path": "/dev/dri", "type": "Directory" }
                }));
                sec_ctx = json!({ "privileged": true });
            }
        }
        let mut env = vec![
            json!({ "name": "OLLAMA_HOST", "value": "0.0.0.0:11434" }),
            json!({ "name": "OLLAMA_KEEP_ALIVE", "value": DEFAULT_KEEP_ALIVE }),
            json!({ "name": "OLLAMA_MAX_LOADED_MODELS", "value": "1" }),
            json!({ "name": "OLLAMA_FLASH_ATTENTION", "value": "1" }),
        ];
        if is_amd && needs_vulkan(&targets) {
            // Default in current releases; explicit for older cached images.
            env.push(json!({ "name": "OLLAMA_VULKAN", "value": "1" }));
        }
        let override_version = if is_amd { hsa_override(&targets) } else { None };
        if let Some(value) = override_version {
            env.push(json!({ "name": "HSA_OVERRIDE_GFX_VERSION", "value": value }));
        }
        emit(
            Level::Info,
            "ollama_start",
            json!({
                "image": image,
                "use_gpu": use_gpu,
                "gpu_vendor": gpu_vendor,
                "gfx_targets": targets.iter().map(|v| gfx_name(*v)).collect::<Vec<_>>(),
                "hsa_override": override_version,
            }),
        );
        let container = json!({
            "name": "ollama",
            "image": image,
            "ports": [{ "containerPort": 11434 }],
            "env": env,
            "resources": { "limits": limits },
            "securityContext": sec_ctx,
            "volumeMounts": volume_mounts
        });
        let deployment = json!({
            "apiVersion": "apps/v1",
            "kind": "Deployment",
            "metadata": {
                "name": OLLAMA_NAME,
                "labels": { "app.botbook.io/ollama": "true" }
            },
            "spec": {
                "replicas": 1,
                "selector": { "matchLabels": { "app.botbook.io/ollama": "true" } },
                "template": {
                    "metadata": { "labels": { "app.botbook.io/ollama": "true" } },
                    "spec": ollama_pod_spec(&container, &volumes)
                }
            }
        });
        let dep_url = format!("{base}/apis/apps/v1/namespaces/{ns}/deployments");
        let existing = http
            .get(format!("{dep_url}/{OLLAMA_NAME}"))
            .bearer_auth(&token)
            .send();
        let dep_ok = match existing {
            Ok(resp) if resp.status().is_success() => http
                .patch(format!("{dep_url}/{OLLAMA_NAME}"))
                .bearer_auth(&token)
                .header("content-type", "application/merge-patch+json")
                .json(&json!({
                    "spec": {
                        "replicas": 1,
                        "template": { "spec": ollama_pod_spec(&container, &volumes) }
                    }
                }))
                .send()
                .map(|r| r.status().is_success())
                .unwrap_or(false),
            _ => http
                .post(&dep_url)
                .bearer_auth(&token)
                .json(&deployment)
                .send()
                .map(|r| r.status().is_success())
                .unwrap_or(false),
        };
        if !dep_ok {
            return Err(Error::DriverUnavailable);
        }
        let service = json!({
            "apiVersion": "v1",
            "kind": "Service",
            "metadata": {
                "name": OLLAMA_NAME,
                "labels": { "app.botbook.io/ollama": "true" }
            },
            "spec": {
                "type": "ClusterIP",
                "selector": { "app.botbook.io/ollama": "true" },
                "ports": [{ "name": "http", "port": 11434, "targetPort": 11434, "protocol": "TCP" }]
            }
        });
        let svc_url = format!("{base}/api/v1/namespaces/{ns}/services");
        let _ = http
            .post(&svc_url)
            .bearer_auth(&token)
            .json(&service)
            .send();
        return Ok(());
    }

    // Docker fallback: recreate or start `botbook-ollama`
    let _ = Command::new("docker")
        .args(["rm", "-f", OLLAMA_NAME])
        .output();
    let vol = format!("{host_mount}:/root/.ollama");
    let is_amd = use_gpu && gpu_vendor.eq_ignore_ascii_case("amd");
    let mut args = vec![
        "run",
        "-d",
        "--name",
        OLLAMA_NAME,
        "--security-opt",
        "no-new-privileges:true",
        "-p",
        "127.0.0.1:11434:11434",
        "-v",
        &vol,
        "-e",
        "OLLAMA_KEEP_ALIVE=5m",
        "-e",
        "OLLAMA_MAX_LOADED_MODELS=1",
        "-e",
        "OLLAMA_FLASH_ATTENTION=1",
    ];
    let targets = amd_gfx_targets();
    let override_env =
        hsa_override(&targets).map(|value| format!("HSA_OVERRIDE_GFX_VERSION={value}"));
    if is_amd {
        if let Some(value) = &override_env {
            args.extend(["-e", value]);
        }
        if needs_vulkan(&targets) {
            args.extend(["-e", "OLLAMA_VULKAN=1"]);
        }
        args.extend([
            "--device",
            "/dev/kfd",
            "--device",
            "/dev/dri",
            "--group-add",
            "video",
        ]);
        args.push(amd_image(&targets));
    } else {
        if use_gpu {
            args.push("--gpus");
            args.push("all");
        }
        args.push(OLLAMA_IMAGE);
    }
    let out = Command::new("docker")
        .args(&args)
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

/// Inspects live state, progress percentage, GPU detection, hardware telemetry, and timestamped logs of Ollama runtime.
pub fn runtime_status() -> OllamaRuntimeStatus {
    let (gpu_detected, gpu_vendor, gpu_summary) = detect_gpu();
    let make_status =
        |state: &str, progress_percent: u8, message: String, logs: String, dep_uses_gpu: bool| {
            OllamaRuntimeStatus {
                state: state.to_owned(),
                progress_percent,
                message,
                logs,
                gpu_detected,
                gpu_vendor: gpu_vendor.clone(),
                gpu_summary: gpu_summary.clone(),
                metrics: collect_system_metrics(
                    gpu_detected,
                    &gpu_vendor,
                    state == "running",
                    dep_uses_gpu,
                ),
            }
        };
    if !crate::desktop_containers::is_enabled() {
        return make_status(
            "disabled",
            0,
            "Lokalni runtime ni vklopljen.".to_owned(),
            String::new(),
            false,
        );
    }
    let ts = utc_stamp();
    if is_k8s_environment() {
        let Some((http, base, ns, token)) = k8s_client() else {
            return make_status(
                "error",
                0,
                "k3s API ni dosegljiv.".to_owned(),
                String::new(),
                false,
            );
        };
        let dep_resp = http
            .get(format!(
                "{base}/apis/apps/v1/namespaces/{ns}/deployments/{OLLAMA_NAME}"
            ))
            .bearer_auth(&token)
            .send();
        let Ok(dep_resp) = dep_resp else {
            return make_status(
                "stopped",
                0,
                "Ollama strežnik še ni ustvarjen.".to_owned(),
                String::new(),
                false,
            );
        };
        if !dep_resp.status().is_success() {
            return make_status(
                "stopped",
                0,
                "Ollama strežnik je ustavljen (klikni Zaženi).".to_owned(),
                String::new(),
                false,
            );
        }
        let dep: Value = dep_resp.json().unwrap_or(Value::Null);
        let dep_uses_gpu = dep
            .pointer("/spec/template/spec/containers/0/image")
            .and_then(Value::as_str)
            .map(|img| img.contains("rocm"))
            .unwrap_or(false)
            || dep
                .pointer("/spec/template/spec/containers/0/resources/limits")
                .and_then(Value::as_object)
                .map(|m| m.contains_key("nvidia.com/gpu") || m.contains_key("amd.com/gpu"))
                .unwrap_or(false)
            || dep
                .pointer("/spec/template/spec/containers/0/volumeMounts")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter().any(|v| {
                        matches!(
                            v.get("mountPath").and_then(Value::as_str),
                            Some("/dev/kfd" | "/dev/dri")
                        )
                    })
                })
                .unwrap_or(false);
        let desired = dep
            .pointer("/spec/replicas")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let ready = dep
            .pointer("/status/readyReplicas")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if desired == 0 {
            return make_status(
                "stopped",
                0,
                "Ollama strežnik je ustavljen (0 RAM/VRAM).".to_owned(),
                String::new(),
                dep_uses_gpu,
            );
        }

        let mut phase = String::new();
        let mut detail = String::new();
        let mut logs = String::new();
        let mut diag_lines = vec![format!("{ts} GPU: {gpu_summary}")];
        let mut pod_ip = String::new();
        if let Ok(svc_resp) = http
            .get(format!(
                "{base}/api/v1/namespaces/{ns}/services/{OLLAMA_NAME}"
            ))
            .bearer_auth(&token)
            .send()
        {
            let svc_status = svc_resp.status();
            if svc_status.is_success()
                && let Ok(svc) = svc_resp.json::<Value>()
            {
                let cip = svc
                    .pointer("/spec/clusterIP")
                    .and_then(Value::as_str)
                    .unwrap_or("—");
                diag_lines.push(format!(
                    "{ts} k3s Service {OLLAMA_NAME}: clusterIP={cip}:11434"
                ));
            } else {
                diag_lines.push(format!("{ts} k3s Service {OLLAMA_NAME}: HTTP {svc_status}"));
            }
        }
        if let Ok(pods_resp) = http
            .get(format!(
                "{base}/api/v1/namespaces/{ns}/pods?labelSelector=app.botbook.io/ollama=true"
            ))
            .bearer_auth(&token)
            .send()
            && pods_resp.status().is_success()
            && let Ok(pods) = pods_resp.json::<Value>()
            && let Some(pod) = pods.pointer("/items/0")
        {
            let pod_name = pod
                .pointer("/metadata/name")
                .and_then(Value::as_str)
                .unwrap_or("?");
            phase = pod
                .pointer("/status/phase")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            pod_ip = pod
                .pointer("/status/podIP")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let restarts = pod
                .pointer("/status/containerStatuses/0/restartCount")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let c_ready = pod
                .pointer("/status/containerStatuses/0/ready")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            diag_lines.push(format!(
                "{ts} k3s Pod {pod_name}: phase={phase} podIP={pod_ip} ready={c_ready} restarts={restarts}"
            ));
            if let Some(reason) = pod
                .pointer("/status/containerStatuses/0/state/waiting/reason")
                .and_then(Value::as_str)
            {
                let msg = pod
                    .pointer("/status/containerStatuses/0/state/waiting/message")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                detail = if msg.is_empty() {
                    reason.to_owned()
                } else {
                    format!("{reason}: {msg}")
                };
                diag_lines.push(format!("{ts} Waiting: {detail}"));
            } else if let Some(term) =
                pod.pointer("/status/containerStatuses/0/lastState/terminated")
            {
                let reason = term
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("Terminated");
                let exit = term.get("exitCode").and_then(Value::as_i64).unwrap_or(-1);
                diag_lines.push(format!("{ts} Last terminated: {reason} (exit {exit})"));
            }
            if let Some(conds) = pod.pointer("/status/conditions").and_then(Value::as_array) {
                for c in conds {
                    if c.get("status").and_then(Value::as_str) == Some("False")
                        && let Some(msg) = c.get("message").and_then(Value::as_str)
                    {
                        if detail.is_empty() {
                            detail = msg.to_owned();
                        }
                        diag_lines.push(format!("{ts} Condition False: {msg}"));
                    }
                }
            }
            if let Ok(log_resp) = http
                .get(format!(
                    "{base}/api/v1/namespaces/{ns}/pods/{pod_name}/log?tailLines=35&timestamps=true"
                ))
                .bearer_auth(&token)
                .send()
            {
                if log_resp.status().is_success() {
                    if let Ok(text) = log_resp.text()
                        && !text.trim().is_empty()
                    {
                        logs = text;
                    }
                } else {
                    diag_lines.push(format!(
                        "{ts} Container stdout logi: HTTP {} (za polne stdout loge dodaj pods/log v k3s Role)",
                        log_resp.status()
                    ));
                }
            }
        }

        // Probe live HTTP connectivity from botbook to resolved Ollama IP
        if let Some(origin) = k8s_resolve_ollama_origin_blocking()
            && let Ok(probe_client) = reqwest::blocking::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(3))
                .build()
        {
            match probe_client.get(format!("{origin}/api/tags")).send() {
                Ok(r) => diag_lines.push(format!(
                    "{ts} HTTP probe {origin}/api/tags -> HTTP {}",
                    r.status()
                )),
                Err(e) => {
                    diag_lines.push(format!("{ts} HTTP probe {origin}/api/tags -> NAPAKA: {e}"))
                }
            }
        }
        let combined_logs = if logs.is_empty() {
            diag_lines.join("\n")
        } else {
            format!("{}\n---\n{}", diag_lines.join("\n"), logs)
        };
        let logs = combined_logs;
        let _ = pod_ip;

        if ready > 0 {
            return make_status(
                "running",
                100,
                format!("Aktiven (k3s {ready}/{desired} ready)"),
                logs,
                dep_uses_gpu,
            );
        }
        let lower = detail.to_ascii_lowercase();
        if lower.contains("insufficient")
            || lower.contains("backoff")
            || lower.contains("errimagepull")
            || lower.contains("failed")
        {
            return make_status(
                "error",
                35,
                format!("Napaka pri zagonu: {detail}"),
                if logs.is_empty() { detail } else { logs },
                dep_uses_gpu,
            );
        }
        let (pct, msg) = if lower.contains("containercreating") || phase == "Pending" {
            (
                50,
                if detail.is_empty() {
                    "Prenašam Ollama sliko / zaganjam pod...".to_owned()
                } else {
                    format!("Se prižiga: {detail}")
                },
            )
        } else if phase == "Running" {
            (
                80,
                "Kontejner teče, čakam na pripravljenost HTTP API...".to_owned(),
            )
        } else {
            (25, "Ustvarjam Ollama pod v k3s...".to_owned())
        };
        return make_status("starting", pct, msg, logs, dep_uses_gpu);
    }

    // Docker fallback
    let inspect = Command::new("docker")
        .args(["inspect", "--format", "{{.State.Status}}", OLLAMA_NAME])
        .output();
    let logs = Command::new("docker")
        .args(["logs", "--timestamps", "--tail", "35", OLLAMA_NAME])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    match inspect {
        Ok(o) if o.status.success() => {
            let st = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            if st == "running" {
                make_status(
                    "running",
                    100,
                    "Ollama kontejner teče".to_owned(),
                    logs,
                    gpu_detected,
                )
            } else {
                make_status("stopped", 0, format!("Ollama kontejner: {st}"), logs, false)
            }
        }
        _ => make_status(
            "stopped",
            0,
            "Ollama kontejner še ni zagnan.".to_owned(),
            String::new(),
            false,
        ),
    }
}

/// Scales the self-managed Ollama runtime down to 0 (frees 100% of VRAM and RAM).
pub fn stop_runtime() -> Result<()> {
    if !crate::desktop_containers::is_enabled() {
        return Err(Error::DriverUnavailable);
    }
    if is_k8s_environment() {
        let (http, base, ns, token) = k8s_client().ok_or(Error::DriverUnavailable)?;
        let resp = http
            .patch(format!(
                "{base}/apis/apps/v1/namespaces/{ns}/deployments/{OLLAMA_NAME}"
            ))
            .bearer_auth(&token)
            .header("content-type", "application/merge-patch+json")
            .json(&json!({ "spec": { "replicas": 0 } }))
            .send()
            .map_err(|_| Error::DriverUnavailable)?;
        if !resp.status().is_success() {
            return Err(Error::DriverUnavailable);
        }
        return Ok(());
    }
    let out = Command::new("docker")
        .args(["stop", OLLAMA_NAME])
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

fn client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|_| Error::DriverUnavailable)
}

fn matches_preset(entry: &OllamaModelRef, preset: &LocalModelPreset) -> bool {
    let targets = [preset.ollama_tag, preset.model, preset.id];
    for candidate in [&entry.name, &entry.model] {
        if candidate.is_empty() {
            continue;
        }
        let base = candidate.strip_suffix(":latest").unwrap_or(candidate);
        if targets.iter().any(|target| {
            candidate.eq_ignore_ascii_case(target) || base.eq_ignore_ascii_case(target)
        }) {
            return true;
        }
    }
    false
}

fn item_status(p: &LocalModelPreset, installed: bool, running: bool) -> LocalModelItemStatus {
    let pull = get_pull(p.id);
    LocalModelItemStatus {
        id: p.id,
        display_name: p.display_name,
        model: p.model,
        ollama_tag: p.ollama_tag,
        quantization: p.quantization,
        vram_gb_estimate: p.vram_gb_estimate,
        installed,
        running,
        pulling: pull.pulling,
        pull_percent: if installed && !pull.pulling {
            100
        } else {
            pull.percent
        },
        pull_status: pull.status,
        pull_completed_mb: pull.completed_mb,
        pull_total_mb: pull.total_mb,
        pull_error: pull.error,
    }
}

pub async fn status() -> LocalModelsStatus {
    let Some(origin) = resolve_origin().await else {
        return LocalModelsStatus {
            enabled: false,
            reachable: false,
            origin: None,
            auto_unload_idle: DEFAULT_KEEP_ALIVE,
            models: LOCAL_MODEL_PRESETS
                .iter()
                .map(|p| item_status(p, false, false))
                .collect(),
        };
    };

    let Ok(http) = client(Duration::from_secs(3)) else {
        return LocalModelsStatus {
            enabled: true,
            reachable: false,
            origin: Some(origin),
            auto_unload_idle: DEFAULT_KEEP_ALIVE,
            models: LOCAL_MODEL_PRESETS
                .iter()
                .map(|p| item_status(p, false, false))
                .collect(),
        };
    };

    let tags_res = http.get(format!("{origin}/api/tags")).send().await;
    let ps_res = http.get(format!("{origin}/api/ps")).send().await;

    let (reachable, installed_list, running_list) = match (tags_res, ps_res) {
        (Ok(tags_resp), Ok(ps_resp)) if tags_resp.status().is_success() => {
            let tags = tags_resp
                .json::<OllamaTags>()
                .await
                .map(|t| t.models)
                .unwrap_or_default();
            let ps = if ps_resp.status().is_success() {
                ps_resp
                    .json::<OllamaTags>()
                    .await
                    .map(|t| t.models)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            (true, tags, ps)
        }
        _ => (false, Vec::new(), Vec::new()),
    };

    let models = LOCAL_MODEL_PRESETS
        .iter()
        .map(|p| {
            let inst = installed_list.iter().any(|m| matches_preset(m, p));
            let run = running_list.iter().any(|m| matches_preset(m, p));
            item_status(p, inst, run)
        })
        .collect();

    LocalModelsStatus {
        enabled: true,
        reachable,
        origin: Some(origin),
        auto_unload_idle: DEFAULT_KEEP_ALIVE,
        models,
    }
}

/// Streams Ollama's NDJSON `/api/pull` response (using `"model"` per Ollama REST API spec)
/// and updates `PullTracker` in real time.
async fn execute_streaming_pull(origin: String, key: String, model_tag: String) {
    let Ok(http) = client(Duration::from_secs(3600)) else {
        update_pull(&key, |p| {
            p.pulling = false;
            p.error = Some("HTTP klient ni na voljo.".to_owned());
        });
        return;
    };
    let resp = http
        .post(format!("{origin}/api/pull"))
        .json(&json!({
            "model": model_tag,
            "stream": true
        }))
        .send()
        .await;
    let mut resp = match resp {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            let status = r.status();
            let body = r.text().await.unwrap_or_default();
            let detail = body.trim();
            update_pull(&key, |p| {
                p.pulling = false;
                p.error = Some(if detail.is_empty() {
                    format!("Ollama /api/pull HTTP {status}")
                } else {
                    format!(
                        "Ollama HTTP {status}: {}",
                        detail.chars().take(240).collect::<String>()
                    )
                });
            });
            return;
        }
        Err(err) => {
            update_pull(&key, |p| {
                p.pulling = false;
                p.error = Some(format!("Povezava z Ollama ({origin}) ni uspela: {err}"));
            });
            return;
        }
    };

    let mut buffer = String::new();
    let mut transport_error = None;
    while let Some(next) = resp.chunk().await.transpose() {
        let chunk = match next {
            Ok(chunk) => chunk,
            Err(err) => {
                transport_error = Some(err.to_string());
                break;
            }
        };
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = buffer.find('\n') {
            let line = buffer[..pos].trim().to_owned();
            buffer.drain(..=pos);
            if line.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                if let Some(err) = val.get("error").and_then(Value::as_str) {
                    update_pull(&key, |p| {
                        p.pulling = false;
                        p.error = Some(err.to_owned());
                    });
                    return;
                }
                let st = val
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let completed = val.get("completed").and_then(Value::as_u64).unwrap_or(0);
                let total = val.get("total").and_then(Value::as_u64).unwrap_or(0);
                update_pull(&key, |p| {
                    if !st.is_empty() {
                        p.status = st.clone();
                    }
                    if total > 0 {
                        p.completed_mb = completed / (1024 * 1024);
                        p.total_mb = total / (1024 * 1024);
                        let pct = ((completed.saturating_mul(100)) / total).min(100) as u8;
                        p.percent = pct.max(1);
                    }
                    if st.eq_ignore_ascii_case("success") {
                        p.percent = 100;
                        p.pulling = false;
                        p.error = None;
                    }
                });
            }
        }
    }
    update_pull(&key, |p| {
        p.pulling = false;
        if p.error.is_none() && !p.status.eq_ignore_ascii_case("success") {
            p.error = Some(incomplete_pull_error(transport_error));
        }
    });
}

/// Error text for a pull that ended without Ollama reporting "success".
fn incomplete_pull_error(transport: Option<String>) -> String {
    match transport {
        Some(err) => format!("Prenos z Ollama je bil prekinjen: {err}"),
        None => "Ollama je končal prenos brez potrditve.".to_owned(),
    }
}

/// Starts a background streaming download for a preset model. Returns immediately once Ollama
/// is confirmed reachable so long multi-GB downloads never time out the HTTP request.
pub async fn install(preset: &LocalModelPreset) -> Result<()> {
    let origin = resolve_origin().await.ok_or(Error::DriverUnavailable)?;
    let probe = client(Duration::from_secs(4))?;
    match probe.get(format!("{origin}/api/tags")).send().await {
        Ok(r) if r.status().is_success() => {}
        Ok(r) => {
            let st = r.status();
            update_pull(preset.id, |p| {
                p.model_tag = preset.ollama_tag.to_owned();
                p.pulling = false;
                p.error = Some(format!("Ollama na {origin}/api/tags je vrnil HTTP {st}"));
            });
            return Err(Error::DriverUnavailable);
        }
        Err(err) => {
            update_pull(preset.id, |p| {
                p.model_tag = preset.ollama_tag.to_owned();
                p.pulling = false;
                p.error = Some(format!("Ollama na {origin} ni dosegljiv: {err}"));
            });
            return Err(Error::DriverUnavailable);
        }
    }
    let key = preset.id.to_owned();
    let tag = preset.ollama_tag.to_owned();
    update_pull(&key, |p| {
        p.model_tag = tag.clone();
        p.pulling = true;
        p.percent = 1;
        p.status = "Začenjam prenos (pulling manifest)...".to_owned();
        p.completed_mb = 0;
        p.total_mb = 0;
        p.error = None;
    });
    tokio::spawn(execute_streaming_pull(origin, key, tag));
    Ok(())
}

/// Starts a background streaming download for any user-specified Ollama model tag (e.g. `qwen3:8b`).
pub async fn pull_custom(model_tag: &str) -> Result<()> {
    let trimmed = model_tag.trim();
    if trimmed.is_empty()
        || trimmed.len() > 160
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'-' | b'_' | b'/'))
    {
        return Err(Error::InvalidInput);
    }
    let origin = resolve_origin().await.ok_or(Error::DriverUnavailable)?;
    let probe = client(Duration::from_secs(4))?;
    if let Err(err) = probe
        .get(format!("{origin}/api/tags"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
    {
        update_pull(trimmed, |p| {
            p.model_tag = trimmed.to_owned();
            p.pulling = false;
            p.error = Some(format!("Ollama na {origin} ni dosegljiv: {err}"));
        });
        return Err(Error::DriverUnavailable);
    }
    let key = trimmed.to_owned();
    let tag = trimmed.to_owned();
    update_pull(&key, |p| {
        p.model_tag = tag.clone();
        p.pulling = true;
        p.percent = 1;
        p.status = "Začenjam prenos (pulling manifest)...".to_owned();
        p.completed_mb = 0;
        p.total_mb = 0;
        p.error = None;
    });
    tokio::spawn(execute_streaming_pull(origin, key, tag));
    Ok(())
}

pub async fn start(preset: &LocalModelPreset) -> Result<()> {
    let origin = resolve_origin().await.ok_or(Error::DriverUnavailable)?;
    let http = client(Duration::from_secs(120))?;
    let resp = http
        .post(format!("{origin}/api/generate"))
        .json(&serde_json::json!({
            "model": preset.ollama_tag,
            "prompt": "",
            "stream": false,
            "keep_alive": DEFAULT_KEEP_ALIVE
        }))
        .send()
        .await
        .map_err(|_| Error::DriverUnavailable)?;
    if !resp.status().is_success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

pub async fn stop(preset: &LocalModelPreset) -> Result<()> {
    let origin = resolve_origin().await.ok_or(Error::DriverUnavailable)?;
    let http = client(Duration::from_secs(15))?;
    let resp = http
        .post(format!("{origin}/api/generate"))
        .json(&serde_json::json!({
            "model": preset.ollama_tag,
            "prompt": "",
            "stream": false,
            "keep_alive": 0
        }))
        .send()
        .await
        .map_err(|_| Error::DriverUnavailable)?;
    if !resp.status().is_success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

/// Idle and total jiffies from the first line of `/proc/stat`.
fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    let mut fields = stat.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    // user nice system idle iowait irq softirq steal; guest time is already inside user.
    let values: Vec<u64> = fields.take(8).filter_map(|v| v.parse().ok()).collect();
    if values.len() < 5 {
        return None;
    }
    Some((values[3] + values[4], values.iter().sum()))
}

fn busy_percent(before: (u64, u64), after: (u64, u64)) -> Option<u8> {
    let total = after.1.checked_sub(before.1).filter(|total| *total > 0)?;
    let idle = after.0.saturating_sub(before.0).min(total);
    Some(((total - idle) * 100 / total) as u8)
}

fn cpu_percent() -> Option<u8> {
    static PREVIOUS: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);
    let read = || cpu_times(&std::fs::read_to_string("/proc/stat").ok()?);
    let mut previous = PREVIOUS.lock().ok()?;
    let before = match *previous {
        Some(before) => before,
        None => {
            let first = read()?;
            std::thread::sleep(std::time::Duration::from_millis(100));
            first
        }
    };
    let now = read()?;
    *previous = Some(now);
    busy_percent(before, now)
}

/// The model pod never calls the cluster, so it gets no service account token.
fn ollama_pod_spec(container: &Value, volumes: &[Value]) -> Value {
    json!({
        "automountServiceAccountToken": false,
        "containers": [container],
        "volumes": volumes
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_pod_gets_no_cluster_credentials() {
        let spec = ollama_pod_spec(&json!({ "name": "ollama" }), &[]);
        assert_eq!(spec["automountServiceAccountToken"], false);
    }

    #[test]
    fn a_pull_that_ends_without_success_reports_why() {
        assert!(incomplete_pull_error(Some("timed out".to_owned())).contains("timed out"));
        assert!(!incomplete_pull_error(None).is_empty());
    }

    #[test]
    fn cpu_usage_is_the_busy_share_between_two_readings() {
        let first = cpu_times("cpu  100 0 100 700 100 0 0 0 5 0\ncpu0 1 2 3 4 5").unwrap();
        assert_eq!(first, (800, 1000));
        let second = cpu_times("cpu  400 0 200 1200 200 0 0 0").unwrap();
        assert_eq!(busy_percent(first, second), Some(40));
        assert_eq!(busy_percent(second, second), None);
        assert!(cpu_times("intr 1 2 3").is_none());
    }
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn pre_vega_cards_use_the_vulkan_image() {
        assert_eq!(amd_image(&[80_003]), OLLAMA_IMAGE);
        for targets in [&[90_000][..], &[100_302], &[80_003, 100_300], &[]] {
            assert_eq!(amd_image(targets), OLLAMA_ROCM_IMAGE, "{targets:?}");
        }
    }

    #[test]
    fn only_a_single_small_rdna2_gpu_gets_the_rocm_override() {
        let node = "cpu_cores_count 0\ngfx_target_version 100302\nvendor_id 4098\n";
        assert_eq!(parse_gfx_target(node), Some(100_302));
        assert_eq!(parse_gfx_target("gfx_target_version 0\n"), None);
        assert_eq!(gfx_name(100_302), "gfx1032");
        assert_eq!(gfx_name(90_012), "gfx90c");
        assert_eq!(hsa_override(&[100_302]), Some("10.3.0"));
        // Supported chips, other families and mixed hosts are left alone.
        for targets in [
            &[100_300][..],
            &[110_002],
            &[100_100],
            &[100_302, 110_002],
            &[],
        ] {
            assert_eq!(hsa_override(targets), None, "{targets:?}");
        }
    }

    #[tokio::test]
    async fn streaming_pull_uses_model_key_parses_progress_and_captures_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(
                req.contains("\"model\":\"qwen3-coder:30b\""),
                "Ollama /api/pull must use 'model' key, got: {req}"
            );
            assert!(
                !req.contains("\"name\":"),
                "Must not use deprecated 'name' key"
            );
            let body = concat!(
                "{\"status\":\"pulling manifest\"}\n",
                "{\"status\":\"downloading\",\"total\":104857600,\"completed\":52428800}\n",
                "{\"status\":\"success\"}\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        execute_streaming_pull(
            format!("http://{addr}"),
            "test-pull-ok".to_owned(),
            "qwen3-coder:30b".to_owned(),
        )
        .await;
        srv.await.unwrap();

        let p = get_pull("test-pull-ok");
        assert!(!p.pulling);
        assert_eq!(p.percent, 100);
        assert_eq!(p.total_mb, 100);
        assert_eq!(p.completed_mb, 50);
        assert!(p.error.is_none());

        // Also test Ollama NDJSON error capture
        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let srv2 = tokio::spawn(async move {
            let (mut sock, _) = listener2.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = "{\"error\":\"pull model manifest: file does not exist\"}\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        execute_streaming_pull(
            format!("http://{addr2}"),
            "test-pull-err".to_owned(),
            "bad/model:nope".to_owned(),
        )
        .await;
        srv2.await.unwrap();
        let pe = get_pull("test-pull-err");
        assert!(!pe.pulling);
        assert_eq!(
            pe.error.as_deref(),
            Some("pull model manifest: file does not exist")
        );
    }
}
