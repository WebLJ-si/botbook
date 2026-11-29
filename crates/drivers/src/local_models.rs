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
use std::path::Path;
use std::process::Command;
use std::time::Duration;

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

fn configured_origin() -> Option<String> {
    if crate::desktop_containers::is_enabled() && is_k8s_environment() {
        // Inside k3s, prefer the in-cluster managed `botbook-ollama` Service (even if a stale
        // loopback `BOTBOOK_LOCAL_MODEL_ORIGIN=http://127.0.0.1:11434` env var is still set).
        let ns = std::fs::read_to_string(K8S_NS_PATH)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        return match ns {
            Some(ns) => Some(format!("http://{OLLAMA_NAME}.{ns}.svc.cluster.local:11434")),
            None => Some(format!("http://{OLLAMA_NAME}:11434")),
        };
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
            phase = pod
                .pointer("/status/phase")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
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
            } else if let Some(conds) = pod.pointer("/status/conditions").and_then(Value::as_array)
            {
                for c in conds {
                    if c.get("status").and_then(Value::as_str) == Some("False")
                        && let Some(msg) = c.get("message").and_then(Value::as_str)
                    {
                        detail = msg.to_owned();
                        break;
                    }
                }
            }
            if let Some(pod_name) = pod.pointer("/metadata/name").and_then(Value::as_str)
                && let Ok(log_resp) = http
                    .get(format!(
                        "{base}/api/v1/namespaces/{ns}/pods/{pod_name}/log?tailLines=25"
                    ))
                    .bearer_auth(&token)
                    .send()
                && log_resp.status().is_success()
                && let Ok(text) = log_resp.text()
            {
                logs = text;
            }
        }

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
        if targets
            .iter()
            .any(|target| candidate.eq_ignore_ascii_case(target))
        {
            return true;
        }
    }
    false
}

pub async fn status() -> LocalModelsStatus {
    let Some(origin) = configured_origin() else {
        return LocalModelsStatus {
            enabled: false,
            reachable: false,
            origin: None,
            auto_unload_idle: DEFAULT_KEEP_ALIVE,
            models: LOCAL_MODEL_PRESETS
                .iter()
                .map(|p| LocalModelItemStatus {
                    id: p.id,
                    display_name: p.display_name,
                    model: p.model,
                    ollama_tag: p.ollama_tag,
                    quantization: p.quantization,
                    vram_gb_estimate: p.vram_gb_estimate,
                    installed: false,
                    running: false,
                })
                .collect(),
        };
    };

    let Ok(http) = client(Duration::from_secs(3)) else {
        return LocalModelsStatus {
            enabled: true,
            reachable: false,
            origin: Some(origin),
            auto_unload_idle: DEFAULT_KEEP_ALIVE,
            models: vec![],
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
        .map(|p| LocalModelItemStatus {
            id: p.id,
            display_name: p.display_name,
            model: p.model,
            ollama_tag: p.ollama_tag,
            quantization: p.quantization,
            vram_gb_estimate: p.vram_gb_estimate,
            installed: installed_list.iter().any(|m| matches_preset(m, p)),
            running: running_list.iter().any(|m| matches_preset(m, p)),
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

pub async fn install(preset: &LocalModelPreset) -> Result<()> {
    let origin = configured_origin().ok_or(Error::DriverUnavailable)?;
    let http = client(Duration::from_secs(1800))?;
    let resp = http
        .post(format!("{origin}/api/pull"))
        .json(&serde_json::json!({
            "name": preset.ollama_tag,
            "stream": false
        }))
        .send()
        .await
        .map_err(|_| Error::DriverUnavailable)?;
    if !resp.status().is_success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

pub async fn start(preset: &LocalModelPreset) -> Result<()> {
    let origin = configured_origin().ok_or(Error::DriverUnavailable)?;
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
    let origin = configured_origin().ok_or(Error::DriverUnavailable)?;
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
