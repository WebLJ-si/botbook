//! Opt-in, loopback-only local model lifecycle manager (install, start, stop/unload on demand).
//! Off by default unless `BOTBOOK_LOCAL_MODEL_ORIGIN` is explicitly set to a canonical loopback origin.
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

#[derive(Debug, Clone, Serialize)]
pub struct OllamaRuntimeStatus {
    pub state: String,
    pub progress_percent: u8,
    pub message: String,
    pub logs: String,
}

const ENV_ORIGIN: &str = "BOTBOOK_LOCAL_MODEL_ORIGIN";
const ENV_DATA_DIR: &str = "DATA_DIR";
const ENV_HOST_DATA_DIR: &str = "BOTBOOK_HOST_DATA_DIR";
const DEFAULT_DATA_DIR: &str = "/data";
const DEFAULT_KEEP_ALIVE: &str = "5m";
const OLLAMA_IMAGE: &str = "ollama/ollama:latest";
const OLLAMA_NAME: &str = "botbook-ollama";
const K8S_TOKEN_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/token";
const K8S_CA_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/ca.crt";
const K8S_NS_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/namespace";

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
        let gpu_key = if gpu_vendor.eq_ignore_ascii_case("amd") {
            "amd.com/gpu"
        } else {
            "nvidia.com/gpu"
        };
        let mut limits = serde_json::Map::new();
        if use_gpu {
            limits.insert(gpu_key.to_owned(), json!("1"));
        }
        let container = json!({
            "name": "ollama",
            "image": OLLAMA_IMAGE,
            "ports": [{ "containerPort": 11434 }],
            "env": [
                { "name": "OLLAMA_HOST", "value": "0.0.0.0:11434" },
                { "name": "OLLAMA_KEEP_ALIVE", "value": DEFAULT_KEEP_ALIVE },
                { "name": "OLLAMA_MAX_LOADED_MODELS", "value": "1" },
                { "name": "OLLAMA_FLASH_ATTENTION", "value": "1" }
            ],
            "resources": { "limits": limits },
            "securityContext": { "allowPrivilegeEscalation": false },
            "volumeMounts": [{ "name": "models-data", "mountPath": "/root/.ollama" }]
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
                    "spec": {
                        "containers": [container],
                        "volumes": [{
                            "name": "models-data",
                            "hostPath": { "path": host_mount, "type": "DirectoryOrCreate" }
                        }]
                    }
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
                        "template": {
                            "spec": {
                                "containers": [container]
                            }
                        }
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
    if use_gpu {
        args.push("--gpus");
        args.push("all");
    }
    args.push(OLLAMA_IMAGE);
    let out = Command::new("docker")
        .args(&args)
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

/// Inspects live state, progress percentage, and recent logs/reasons of the self-managed Ollama runtime.
pub fn runtime_status() -> OllamaRuntimeStatus {
    if !crate::desktop_containers::is_enabled() {
        return OllamaRuntimeStatus {
            state: "disabled".to_owned(),
            progress_percent: 0,
            message: "Lokalni runtime ni vklopljen.".to_owned(),
            logs: String::new(),
        };
    }
    if is_k8s_environment() {
        let Some((http, base, ns, token)) = k8s_client() else {
            return OllamaRuntimeStatus {
                state: "error".to_owned(),
                progress_percent: 0,
                message: "k3s API ni dosegljiv.".to_owned(),
                logs: String::new(),
            };
        };
        let dep_resp = http
            .get(format!(
                "{base}/apis/apps/v1/namespaces/{ns}/deployments/{OLLAMA_NAME}"
            ))
            .bearer_auth(&token)
            .send();
        let Ok(dep_resp) = dep_resp else {
            return OllamaRuntimeStatus {
                state: "stopped".to_owned(),
                progress_percent: 0,
                message: "Ollama strežnik še ni ustvarjen.".to_owned(),
                logs: String::new(),
            };
        };
        if !dep_resp.status().is_success() {
            return OllamaRuntimeStatus {
                state: "stopped".to_owned(),
                progress_percent: 0,
                message: "Ollama strežnik je ustavljen (klikni Zaženi).".to_owned(),
                logs: String::new(),
            };
        }
        let dep: Value = dep_resp.json().unwrap_or(Value::Null);
        let desired = dep
            .pointer("/spec/replicas")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let ready = dep
            .pointer("/status/readyReplicas")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if desired == 0 {
            return OllamaRuntimeStatus {
                state: "stopped".to_owned(),
                progress_percent: 0,
                message: "Ollama strežnik je ustavljen (0 RAM/VRAM).".to_owned(),
                logs: String::new(),
            };
        }

        let mut phase = String::new();
        let mut detail = String::new();
        let mut logs = String::new();
        let mut diag_lines = Vec::new();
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
                diag_lines.push(format!("k3s Service {OLLAMA_NAME}: clusterIP={cip}:11434"));
            } else {
                diag_lines.push(format!("k3s Service {OLLAMA_NAME}: HTTP {svc_status}"));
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
                "k3s Pod {pod_name}: phase={phase} podIP={pod_ip} ready={c_ready} restarts={restarts}"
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
                diag_lines.push(format!("Waiting: {detail}"));
            } else if let Some(term) =
                pod.pointer("/status/containerStatuses/0/lastState/terminated")
            {
                let reason = term
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("Terminated");
                let exit = term.get("exitCode").and_then(Value::as_i64).unwrap_or(-1);
                diag_lines.push(format!("Last terminated: {reason} (exit {exit})"));
            }
            if let Some(conds) = pod.pointer("/status/conditions").and_then(Value::as_array) {
                for c in conds {
                    if c.get("status").and_then(Value::as_str) == Some("False")
                        && let Some(msg) = c.get("message").and_then(Value::as_str)
                    {
                        if detail.is_empty() {
                            detail = msg.to_owned();
                        }
                        diag_lines.push(format!("Condition False: {msg}"));
                    }
                }
            }
            if let Ok(log_resp) = http
                .get(format!(
                    "{base}/api/v1/namespaces/{ns}/pods/{pod_name}/log?tailLines=25"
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
                        "Container stdout logi: HTTP {} (za polne stdout loge dodaj pods/log v k3s Role)",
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
                    "HTTP probe {origin}/api/tags -> HTTP {}",
                    r.status()
                )),
                Err(e) => diag_lines.push(format!("HTTP probe {origin}/api/tags -> NAPAKA: {e}")),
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
            return OllamaRuntimeStatus {
                state: "running".to_owned(),
                progress_percent: 100,
                message: format!("Aktiven (k3s {ready}/{desired} ready)"),
                logs,
            };
        }
        let lower = detail.to_ascii_lowercase();
        if lower.contains("insufficient")
            || lower.contains("backoff")
            || lower.contains("errimagepull")
            || lower.contains("failed")
        {
            return OllamaRuntimeStatus {
                state: "error".to_owned(),
                progress_percent: 35,
                message: format!("Napaka pri zagonu: {detail}"),
                logs: if logs.is_empty() { detail } else { logs },
            };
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
        return OllamaRuntimeStatus {
            state: "starting".to_owned(),
            progress_percent: pct,
            message: msg,
            logs,
        };
    }

    // Docker fallback
    let inspect = Command::new("docker")
        .args(["inspect", "--format", "{{.State.Status}}", OLLAMA_NAME])
        .output();
    let logs = Command::new("docker")
        .args(["logs", "--tail", "25", OLLAMA_NAME])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    match inspect {
        Ok(o) if o.status.success() => {
            let st = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            if st == "running" {
                OllamaRuntimeStatus {
                    state: "running".to_owned(),
                    progress_percent: 100,
                    message: "Ollama kontejner teče".to_owned(),
                    logs,
                }
            } else {
                OllamaRuntimeStatus {
                    state: "stopped".to_owned(),
                    progress_percent: 0,
                    message: format!("Ollama kontejner: {st}"),
                    logs,
                }
            }
        }
        _ => OllamaRuntimeStatus {
            state: "stopped".to_owned(),
            progress_percent: 0,
            message: "Ollama kontejner še ni zagnan.".to_owned(),
            logs: String::new(),
        },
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
    while let Ok(Some(chunk)) = resp.chunk().await {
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
    });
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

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
