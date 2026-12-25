//! Opt-in virtual desktop container manager (off by default unless `BOTBOOK_DESKTOP_RUNNER_ENABLED=1`).
//! Supports both Docker CLI (Docker/Compose hosts) and in-cluster Kubernetes/k3s API (TrueNAS SCALE Dragonfish).
//! Strictly scoped to `botbook-desktop-*` workloads with resource caps and `/data/desktops/<name>` storage.
use base64::{Engine, engine::general_purpose::STANDARD};
use botbook_core::{Error, Result, Secret, Uuid, log};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const ENV_ENABLED: &str = "BOTBOOK_DESKTOP_RUNNER_ENABLED";
const ENV_DATA_DIR: &str = "DATA_DIR";
const ENV_HOST_DATA_DIR: &str = "BOTBOOK_HOST_DATA_DIR";
const ENV_BIND_HOST: &str = "BOTBOOK_DESKTOP_BIND_HOST";
const DEFAULT_DATA_DIR: &str = "/data";
const DEFAULT_BIND_HOST: &str = "127.0.0.1";
const DESKTOP_IMAGE: &str = "lscr.io/linuxserver/webtop:ubuntu-xfce";
const PREFIX: &str = "botbook-desktop-";
const K8S_TOKEN_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/token";
const K8S_CA_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/ca.crt";
const K8S_NS_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/namespace";
const K8S_LABEL_SELECTOR: &str = "app.botbook.io/desktop=true";
/// The user name of every desktop's own sign-in; the password differs per desktop.
pub const DESKTOP_USER: &str = "botbook";
const USER_ENV: &str = "CUSTOM_USER";
const PASSWORD_ENV: &str = "PASSWORD";
/// Marks a Docker desktop which was created with a sign-in.
const PASSWORD_LABEL: &str = "app.botbook.io/password";

/// The `Authorization` value with which the gateway signs in to a desktop.
pub fn authorization(password: &Secret) -> Secret {
    let pair = format!("{DESKTOP_USER}:{}", password.expose());
    Secret::new(format!("Basic {}", STANDARD.encode(pair)))
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopContainerInfo {
    pub name: String,
    pub state: String,
    pub status: String,
    pub cpu_percent: String,
    pub mem_usage: String,
    pub mem_percent: String,
    pub net_io: String,
    pub url: Option<String>,
    /// Path under which the desktop serves itself once it can also be opened through Botbook.
    pub web_path: Option<String>,
    pub logs: String,
    /// False for a desktop created before desktops had their own sign-in.
    pub has_password: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopContainersStatus {
    pub enabled: bool,
    pub docker_reachable: bool,
    pub containers: Vec<DesktopContainerInfo>,
}

pub fn is_enabled() -> bool {
    std::env::var(ENV_ENABLED)
        .map(|v| matches!(v.trim(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

pub fn valid_container_name(name: &str) -> bool {
    name.starts_with(PREFIX)
        && name.len() > PREFIX.len()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn organization_prefix(org: Uuid) -> String {
    format!("{PREFIX}{}-", org.simple())
}

pub fn owns_container_name(org: Uuid, name: &str) -> bool {
    valid_container_name(name) && name.starts_with(&organization_prefix(org))
}

fn scoped_name(org: Uuid, label: &str) -> Result<String> {
    if label.trim().is_empty() || label.len() > 200 || label.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    let suffix = Uuid::new_v4().simple().to_string();
    Ok(format!("{}{}", organization_prefix(org), &suffix[..12]))
}

fn bind_host() -> String {
    match std::env::var(ENV_BIND_HOST).ok().as_deref().map(str::trim) {
        Some("0.0.0.0") => "0.0.0.0".to_owned(),
        _ => DEFAULT_BIND_HOST.to_owned(),
    }
}

fn parse_desktop_port(ports: &str) -> Option<String> {
    // Matches "127.0.0.1:3001->3001/tcp", "0.0.0.0:3001->3001/tcp", or legacy "->3000/tcp"
    for part in ports.split(',') {
        let trimmed = part.trim();
        let (host, rest) = if let Some(rest) = trimmed.strip_prefix("127.0.0.1:") {
            ("127.0.0.1", rest)
        } else if let Some(rest) = trimmed.strip_prefix("0.0.0.0:") {
            ("0.0.0.0", rest)
        } else {
            continue;
        };
        if let Some((host_port, target)) = rest.split_once("->")
            && host_port.chars().all(|c| c.is_ascii_digit())
            && !host_port.is_empty()
        {
            let scheme = if target.starts_with("3001/") {
                "https"
            } else {
                "http"
            };
            return Some(format!("{scheme}://{host}:{host_port}"));
        }
    }
    None
}

fn is_k8s_environment() -> bool {
    Path::new(K8S_TOKEN_PATH).is_file() && Path::new(K8S_NS_PATH).is_file()
}

struct K8sClient {
    http: reqwest::blocking::Client,
    base_url: String,
    namespace: String,
    token: String,
}

impl K8sClient {
    fn from_in_cluster() -> Option<Self> {
        let token = std::fs::read_to_string(K8S_TOKEN_PATH)
            .ok()?
            .trim()
            .to_owned();
        let namespace = std::fs::read_to_string(K8S_NS_PATH).ok()?.trim().to_owned();
        let ca_pem = std::fs::read(K8S_CA_PATH).ok()?;
        if token.is_empty() || namespace.is_empty() {
            return None;
        }
        let cert = reqwest::Certificate::from_pem(&ca_pem).ok()?;
        let http = reqwest::blocking::Client::builder()
            .add_root_certificate(cert)
            .timeout(Duration::from_secs(10))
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
        let base_url = if host.contains(':') {
            format!("https://[{host}]:{port}")
        } else {
            format!("https://{host}:{port}")
        };
        Some(Self {
            http,
            base_url,
            namespace,
            token,
        })
    }

    fn get_json(&self, path: &str) -> Option<Value> {
        let resp = self
            .http
            .get(format!("{}{path}", self.base_url))
            .bearer_auth(&self.token)
            .send()
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.json::<Value>().ok()
    }
}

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

fn k8s_list(org: Uuid) -> DesktopContainersStatus {
    let Some(k8s) = K8sClient::from_in_cluster() else {
        return DesktopContainersStatus {
            enabled: true,
            docker_reachable: false,
            containers: Vec::new(),
        };
    };
    let Some(deployments) = k8s.get_json(&format!(
        "/apis/apps/v1/namespaces/{}/deployments?labelSelector={K8S_LABEL_SELECTOR},app.botbook.io/organization={org}",
        k8s.namespace
    )) else {
        return DesktopContainersStatus {
            enabled: true,
            docker_reachable: false,
            containers: Vec::new(),
        };
    };

    let mut ports_by_name = HashMap::<String, (u64, u64)>::new();
    if let Some(services) = k8s.get_json(&format!("/api/v1/namespaces/{}/services", k8s.namespace))
        && let Some(items) = services.get("items").and_then(Value::as_array)
    {
        for svc in items {
            if let Some(name) = svc.pointer("/metadata/name").and_then(Value::as_str)
                && valid_container_name(name)
                && let Some(ports) = svc.pointer("/spec/ports").and_then(Value::as_array)
            {
                // Prefer port 3001 (HTTPS) if present, otherwise take the first exposed port
                let picked = ports
                    .iter()
                    .find(|p| p.get("port").and_then(Value::as_u64) == Some(3001))
                    .or_else(|| ports.first());
                if let Some(p) = picked
                    && let Some(node_port) = p.get("nodePort").and_then(Value::as_u64)
                {
                    let target_port = p.get("port").and_then(Value::as_u64).unwrap_or(3001);
                    ports_by_name.insert(name.to_owned(), (target_port, node_port));
                }
            }
        }
    }

    let mut pod_details = HashMap::<String, (String, String)>::new();
    if let Some(pods) = k8s.get_json(&format!(
        "/api/v1/namespaces/{}/pods?labelSelector={K8S_LABEL_SELECTOR},app.botbook.io/organization={org}",
        k8s.namespace
    )) && let Some(items) = pods.get("items").and_then(Value::as_array)
    {
        for pod in items {
            let Some(name) = pod
                .pointer("/metadata/labels/app.botbook.io~1desktop-name")
                .and_then(Value::as_str)
            else {
                continue;
            };
            let pod_name = pod
                .pointer("/metadata/name")
                .and_then(Value::as_str)
                .unwrap_or("?");
            let phase = pod
                .pointer("/status/phase")
                .and_then(Value::as_str)
                .unwrap_or("");
            let pod_ip = pod
                .pointer("/status/podIP")
                .and_then(Value::as_str)
                .unwrap_or("—");
            let c_ready = pod
                .pointer("/status/containerStatuses/0/ready")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let restarts = pod
                .pointer("/status/containerStatuses/0/restartCount")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let ts = utc_stamp();
            let mut diag = vec![format!(
                "{ts} Pod {pod_name}: phase={phase} podIP={pod_ip} ready={c_ready} restarts={restarts}"
            )];
            let mut detail = phase.to_owned();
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
                diag.push(format!("{ts} Waiting: {detail}"));
            } else if let Some(conds) = pod.pointer("/status/conditions").and_then(Value::as_array)
            {
                for c in conds {
                    if c.get("status").and_then(Value::as_str) == Some("False")
                        && let Some(msg) = c.get("message").and_then(Value::as_str)
                    {
                        detail = msg.to_owned();
                        diag.push(format!("{ts} Condition False: {msg}"));
                        break;
                    }
                }
            }
            let mut logs = String::new();
            if let Ok(log_resp) = k8s
                .http
                .get(format!(
                    "{}/api/v1/namespaces/{}/pods/{pod_name}/log?tailLines=30&timestamps=true",
                    k8s.base_url, k8s.namespace
                ))
                .bearer_auth(&k8s.token)
                .send()
            {
                if log_resp.status().is_success() {
                    if let Ok(text) = log_resp.text()
                        && !text.trim().is_empty()
                    {
                        logs = text;
                    }
                } else {
                    diag.push(format!(
                        "{ts} Container logi: HTTP {} (za polne stdout loge dodaj pods/log v k3s Role)",
                        log_resp.status()
                    ));
                }
            }
            let full_logs = if logs.is_empty() {
                diag.join("\n")
            } else {
                format!("{}\n---\n{}", diag.join("\n"), logs)
            };
            pod_details.insert(name.to_owned(), (detail, full_logs));
        }
    }

    let mut metrics_by_name = HashMap::<String, (String, String)>::new();
    if let Some(metrics) = k8s.get_json(&format!(
        "/apis/metrics.k8s.io/v1beta1/namespaces/{}/pods?labelSelector={K8S_LABEL_SELECTOR},app.botbook.io/organization={org}",
        k8s.namespace
    )) && let Some(items) = metrics.get("items").and_then(Value::as_array)
    {
        for pod in items {
            if let Some(name) = pod
                .pointer("/metadata/labels/app.botbook.io~1desktop-name")
                .and_then(Value::as_str)
            {
                let cpu = pod
                    .pointer("/containers/0/usage/cpu")
                    .and_then(Value::as_str)
                    .unwrap_or("0")
                    .to_owned();
                let mem = pod
                    .pointer("/containers/0/usage/memory")
                    .and_then(Value::as_str)
                    .unwrap_or("0")
                    .to_owned();
                metrics_by_name.insert(name.to_owned(), (cpu, mem));
            }
        }
    }

    let mut containers = Vec::new();
    if let Some(items) = deployments.get("items").and_then(Value::as_array) {
        for dep in items {
            let Some(name) = dep.pointer("/metadata/name").and_then(Value::as_str) else {
                continue;
            };
            if !valid_container_name(name) {
                continue;
            }
            let desired = dep
                .pointer("/spec/replicas")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let ready = dep
                .pointer("/status/readyReplicas")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let state = if ready > 0 {
                "running"
            } else if desired > 0 {
                "starting"
            } else {
                "exited"
            };
            let (cpu_percent, mem_usage) = metrics_by_name
                .remove(name)
                .unwrap_or_else(|| ("k3s".to_owned(), "—".to_owned()));
            let (pod_detail, logs) = pod_details.remove(name).unwrap_or_default();
            let status_text = if ready > 0 {
                let proto = ports_by_name
                    .get(name)
                    .map(|(tp, _)| if *tp == 3001 { "HTTPS" } else { "HTTP" })
                    .unwrap_or("HTTPS");
                format!("k3s {ready}/{desired} ready ({proto})")
            } else if desired > 0 && !pod_detail.is_empty() {
                format!("k3s {ready}/{desired} · {pod_detail}")
            } else {
                format!("k3s {ready}/{desired} ready")
            };
            let url = ports_by_name.get(name).map(|(tp, np)| {
                let scheme = if *tp == 3001 { "https" } else { "http" };
                format!("{scheme}://0.0.0.0:{np}")
            });
            containers.push(DesktopContainerInfo {
                name: name.to_owned(),
                state: state.to_owned(),
                status: status_text,
                cpu_percent,
                mem_usage,
                mem_percent: "—".to_owned(),
                net_io: "k3s".to_owned(),
                url,
                web_path: subfolder(dep),
                logs,
                has_password: has_password(dep),
            });
        }
    }

    DesktopContainersStatus {
        enabled: true,
        docker_reachable: true,
        containers,
    }
}

const SUBFOLDER_ENV: &str = "SUBFOLDER";

/// The path the gateway forwards to this desktop; the image needs both slashes.
fn web_path(name: &str) -> String {
    format!("/desktop/{name}/")
}

fn env_value<'a>(deployment: &'a Value, name: &str) -> Option<&'a str> {
    deployment["spec"]["template"]["spec"]["containers"]
        .as_array()?
        .iter()
        .flat_map(|container| container["env"].as_array().into_iter().flatten())
        .find(|variable| variable["name"] == name)
        .and_then(|variable| variable["value"].as_str())
}

/// The desktop's own web path, when its container was told about it.
fn subfolder(deployment: &Value) -> Option<String> {
    let name = deployment["metadata"]["name"].as_str()?;
    env_value(deployment, SUBFOLDER_ENV)
        .filter(|value| *value == web_path(name))
        .map(str::to_owned)
}

fn has_password(deployment: &Value) -> bool {
    env_value(deployment, PASSWORD_ENV).is_some_and(|value| !value.is_empty())
}

/// What Botbook tells a desktop: the path it is served under and its own sign-in.
// shortcut: the password is a plain environment value of the Deployment; move it to a cluster
// Secret once the app's Role is known to allow managing secrets.
fn desktop_env(name: &str, password: &Secret) -> [Value; 3] {
    [
        json!({ "name": SUBFOLDER_ENV, "value": web_path(name) }),
        json!({ "name": USER_ENV, "value": DESKTOP_USER }),
        json!({ "name": PASSWORD_ENV, "value": password.expose() }),
    ]
}

/// Tells an existing desktop its web path and sign-in. The container restarts once.
fn expose_patch(name: &str, password: &Secret) -> Value {
    json!({ "spec": {
        // The old container ends first: a rolling update would keep it, still without the sign-in,
        // whenever a small host cannot fit both.
        "strategy": { "type": "Recreate", "rollingUpdate": null },
        "template": { "spec": {
            "automountServiceAccountToken": false,
            "containers": [ { "name": "webtop", "env": desktop_env(name, password) } ]
        } }
    } })
}

/// Desktops can be reached through Botbook's own port only where the gateway can resolve them.
pub fn proxy_available() -> bool {
    is_enabled() && is_k8s_environment()
}

fn desktop_requests() -> Value {
    json!({ "cpu": "250m", "memory": "512Mi" })
}

/// Starting also lowers the reservation of a desktop created by an earlier version. A strategic
/// merge keeps the rest of the container, including its limits and data volume.
fn start_patch() -> Value {
    json!({ "spec": { "replicas": 1, "template": { "spec": {
        "automountServiceAccountToken": false,
        "containers": [ { "name": "webtop", "resources": { "requests": desktop_requests() } } ]
    } } } })
}

/// The chosen size is a cap. Reserving all of it left a small host unable to schedule a second
/// desktop, or any CLI pod ("Insufficient cpu").
fn desktop_resources(cpus: u8, memory_mb: u32) -> Value {
    json!({
        "requests": desktop_requests(),
        "limits": { "cpu": cpus.to_string(), "memory": format!("{memory_mb}Mi") }
    })
}

/// A refused create must be visible in the server log; the API only reports "unavailable".
fn accepted(response: reqwest::blocking::Response, kind: &str) -> Result<()> {
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    let message = response
        .json::<Value>()
        .ok()
        .and_then(|body| body["message"].as_str().map(str::to_owned))
        .unwrap_or_default();
    log::emit(
        log::Level::Error,
        "desktop_create_refused",
        json!({
            "kind": kind,
            "status": status.as_u16(),
            "message": message.chars().take(200).collect::<String>(),
        }),
    );
    Err(Error::DriverUnavailable)
}

fn desktop_deployment(
    org: Uuid,
    name: &str,
    cpus: u8,
    memory_mb: u32,
    host_mount: &str,
    password: &Secret,
) -> Value {
    let puid = std::env::var("PUID").unwrap_or_else(|_| "568".to_owned());
    let pgid = std::env::var("PGID").unwrap_or_else(|_| "568".to_owned());
    let mut env = vec![
        json!({ "name": "PUID", "value": puid }),
        json!({ "name": "PGID", "value": pgid }),
        json!({ "name": "TZ", "value": "Europe/Ljubljana" }),
    ];
    env.extend(desktop_env(name, password));
    json!({
        "apiVersion": "apps/v1",
        "kind": "Deployment",
        "metadata": {
            "name": name,
            "labels": {
                "app.botbook.io/desktop": "true",
                "app.botbook.io/desktop-name": name,
                "app.botbook.io/organization": org.to_string()
            }
        },
        "spec": {
            "replicas": 1,
            // One desktop, one data folder: never two containers at once.
            "strategy": { "type": "Recreate" },
            "selector": {
                "matchLabels": { "app.botbook.io/desktop-name": name,
                "app.botbook.io/organization": org.to_string() }
            },
            "template": {
                "metadata": {
                    "labels": {
                        "app.botbook.io/desktop": "true",
                        "app.botbook.io/desktop-name": name,
                "app.botbook.io/organization": org.to_string()
                    }
                },
                "spec": {
                    // LinuxServer webtop runs s6-overlay + XFCE + Selkies + browsers which require
                    // Unconfined seccomp and 1Gi /dev/shm (documented in LinuxServer Kubernetes docs).
                    "securityContext": {
                        "seccompProfile": { "type": "Unconfined" }
                    },
                    // A desktop never calls the cluster, and whoever uses it is root inside it.
                    "automountServiceAccountToken": false,
                    "containers": [{
                        "name": "webtop",
                        "image": DESKTOP_IMAGE,
                        "ports": [
                            { "name": "vnc-https", "containerPort": 3001 },
                            { "name": "vnc-http", "containerPort": 3000 }
                        ],
                        "env": env,
                        "readinessProbe": {
                            "tcpSocket": { "port": 3001 },
                            "initialDelaySeconds": 8,
                            "periodSeconds": 5,
                            "timeoutSeconds": 3
                        },
                        "resources": desktop_resources(cpus, memory_mb),
                        "volumeMounts": [
                            { "name": "desktop-data", "mountPath": "/config" },
                            { "name": "desktop-data", "mountPath": "/data" },
                            { "name": "dshm", "mountPath": "/dev/shm" }
                        ]
                    }],
                    "volumes": [
                        {
                            "name": "desktop-data",
                            "hostPath": {
                                "path": host_mount,
                                "type": "DirectoryOrCreate"
                            }
                        },
                        {
                            "name": "dshm",
                            "emptyDir": {
                                "medium": "Memory",
                                "sizeLimit": "1Gi"
                            }
                        }
                    ]
                }
            }
        }
    })
}

fn k8s_create(
    org: Uuid,
    name: &str,
    cpus: u8,
    memory_mb: u32,
    port: u16,
    host_mount: &str,
    password: &Secret,
) -> Result<()> {
    let k8s = K8sClient::from_in_cluster().ok_or(Error::DriverUnavailable)?;
    let deployment = desktop_deployment(org, name, cpus, memory_mb, host_mount, password);
    let dep_resp = k8s
        .http
        .post(format!(
            "{}/apis/apps/v1/namespaces/{}/deployments",
            k8s.base_url, k8s.namespace
        ))
        .bearer_auth(&k8s.token)
        .json(&deployment)
        .send()
        .map_err(|_| Error::DriverUnavailable)?;
    accepted(dep_resp, "deployment")?;

    k8s_create_service_or_rollback(&k8s, org, name, port)
}

/// The caller reports a failed create, so a deployment left without its service must not stay.
fn k8s_create_service_or_rollback(k8s: &K8sClient, org: Uuid, name: &str, port: u16) -> Result<()> {
    let Err(err) = k8s_create_service(k8s, org, name, Some(port)) else {
        return Ok(());
    };
    let _ = k8s
        .http
        .delete(format!(
            "{}/apis/apps/v1/namespaces/{}/deployments/{name}",
            k8s.base_url, k8s.namespace
        ))
        .bearer_auth(&k8s.token)
        .send();
    Err(err)
}

fn desktop_service(org: Uuid, name: &str, node_port: Option<u16>) -> Value {
    let mut port_spec = json!({
        "name": "vnc-https",
        "port": 3001,
        "targetPort": 3001,
        "protocol": "TCP"
    });
    if let Some(port) = node_port.filter(|port| (30000..=32767).contains(port))
        && let Some(obj) = port_spec.as_object_mut()
    {
        obj.insert("nodePort".to_owned(), json!(port));
    }
    json!({
        "apiVersion": "v1",
        "kind": "Service",
        "metadata": {
            "name": name,
            "labels": {
                "app.botbook.io/desktop": "true",
                "app.botbook.io/desktop-name": name,
                "app.botbook.io/organization": org.to_string()
            }
        },
        "spec": {
            "type": "NodePort",
            "selector": { "app.botbook.io/desktop-name": name,
                "app.botbook.io/organization": org.to_string() },
            "ports": [port_spec]
        }
    })
}

/// The address inside the cluster where the gateway reaches a desktop. It is given as an IP so
/// that the gateway does not depend on the pod resolving cluster names.
pub fn proxy_address(name: &str) -> Option<std::net::IpAddr> {
    let k8s = K8sClient::from_in_cluster()?;
    cluster_ip(&k8s.get_json(&format!(
        "/api/v1/namespaces/{}/services/{name}",
        k8s.namespace
    ))?)
}

fn cluster_ip(service: &Value) -> Option<std::net::IpAddr> {
    service.pointer("/spec/clusterIP")?.as_str()?.parse().ok()
}

/// The service is what gives a desktop its address. An existing one is kept as it is.
fn k8s_create_service(
    k8s: &K8sClient,
    org: Uuid,
    name: &str,
    node_port: Option<u16>,
) -> Result<()> {
    let response = k8s
        .http
        .post(format!(
            "{}/api/v1/namespaces/{}/services",
            k8s.base_url, k8s.namespace
        ))
        .bearer_auth(&k8s.token)
        .json(&desktop_service(org, name, node_port))
        .send()
        .map_err(|_| Error::DriverUnavailable)?;
    if response.status() == reqwest::StatusCode::CONFLICT {
        return Ok(());
    }
    accepted(response, "service")
}

fn k8s_control(org: Uuid, name: &str, action: &str, password: &Secret) -> Result<()> {
    let k8s = K8sClient::from_in_cluster().ok_or(Error::DriverUnavailable)?;
    let dep_url = format!(
        "{}/apis/apps/v1/namespaces/{}/deployments/{name}",
        k8s.base_url, k8s.namespace
    );
    let deployment = k8s
        .get_json(&format!(
            "/apis/apps/v1/namespaces/{}/deployments/{name}",
            k8s.namespace
        ))
        .ok_or(Error::NotFound)?;
    if deployment
        .pointer("/metadata/labels/app.botbook.io~1organization")
        .and_then(Value::as_str)
        != Some(org.to_string().as_str())
    {
        return Err(Error::Forbidden);
    }
    if action == "remove"
        && let Some(service) = k8s.get_json(&format!(
            "/api/v1/namespaces/{}/services/{name}",
            k8s.namespace
        ))
        && service
            .pointer("/metadata/labels/app.botbook.io~1organization")
            .and_then(Value::as_str)
            != Some(org.to_string().as_str())
    {
        return Err(Error::Forbidden);
    }
    if action == "start" {
        // A desktop whose service was never created, or got lost, runs without an address.
        k8s_create_service(&k8s, org, name, None)?;
        // Patching a running desktop could restart it and lose the open session.
        if deployment
            .pointer("/status/readyReplicas")
            .and_then(Value::as_i64)
            .is_some_and(|ready| ready > 0)
        {
            return Ok(());
        }
    }
    match action {
        "start" | "stop" | "expose" => {
            let (content_type, patch) = if action == "start" {
                ("application/strategic-merge-patch+json", start_patch())
            } else if action == "expose" {
                (
                    "application/strategic-merge-patch+json",
                    expose_patch(name, password),
                )
            } else {
                (
                    "application/merge-patch+json",
                    json!({ "spec": { "replicas": 0 } }),
                )
            };
            let resp = k8s
                .http
                .patch(&dep_url)
                .bearer_auth(&k8s.token)
                .header("content-type", content_type)
                .json(&patch)
                .send()
                .map_err(|_| Error::DriverUnavailable)?;
            if !resp.status().is_success() {
                return Err(Error::DriverUnavailable);
            }
            Ok(())
        }
        "remove" => {
            let resp = k8s
                .http
                .delete(&dep_url)
                .bearer_auth(&k8s.token)
                .send()
                .map_err(|_| Error::DriverUnavailable)?;
            let _ = k8s
                .http
                .delete(format!(
                    "{}/api/v1/namespaces/{}/services/{name}",
                    k8s.base_url, k8s.namespace
                ))
                .bearer_auth(&k8s.token)
                .send();
            if !resp.status().is_success() {
                return Err(Error::DriverUnavailable);
            }
            Ok(())
        }
        _ => Err(Error::InvalidInput),
    }
}

/// Desktops among `deployments` without a service of the same name, with their organization.
fn desktops_without_service(deployments: &Value, services: &Value) -> Vec<(Uuid, String)> {
    let names: std::collections::HashSet<&str> = services["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|service| service["metadata"]["name"].as_str())
        .collect();
    deployments["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|deployment| {
            let metadata = &deployment["metadata"];
            let name = metadata["name"].as_str()?;
            let org = metadata["labels"]["app.botbook.io/organization"]
                .as_str()
                .and_then(|value| Uuid::parse_str(value).ok())?;
            (owns_container_name(org, name) && !names.contains(name))
                .then(|| (org, name.to_owned()))
        })
        .collect()
}

/// Recreates missing desktop services. An app update on the host can remove them, which leaves a
/// desktop running without an address.
pub fn restore_services() {
    if !is_enabled() || !is_k8s_environment() {
        return;
    }
    let Some(k8s) = K8sClient::from_in_cluster() else {
        return;
    };
    // Both lists must be readable, otherwise nothing is known to be missing.
    let (Some(deployments), Some(services)) = (
        k8s.get_json(&format!(
            "/apis/apps/v1/namespaces/{}/deployments?labelSelector={K8S_LABEL_SELECTOR}",
            k8s.namespace
        )),
        k8s.get_json(&format!("/api/v1/namespaces/{}/services", k8s.namespace)),
    ) else {
        return;
    };
    for (org, name) in desktops_without_service(&deployments, &services) {
        if k8s_create_service(&k8s, org, &name, None).is_ok() {
            log::emit(
                log::Level::Info,
                "desktop_service_restored",
                json!({ "desktop": name }),
            );
        }
    }
}

pub fn list(org: Uuid) -> DesktopContainersStatus {
    if !is_enabled() {
        return DesktopContainersStatus {
            enabled: false,
            docker_reachable: false,
            containers: Vec::new(),
        };
    }
    if is_k8s_environment() {
        return k8s_list(org);
    }
    let organization_label = format!("label=app.botbook.io/organization={org}");
    let ps = Command::new("docker")
        .args([
            "ps",
            "-a",
            "--filter",
            "name=^/botbook-desktop-",
            "--filter",
            &organization_label,
            "--format",
            "{{.Names}}\t{{.State}}\t{{.Status}}\t{{.Ports}}\t{{.Label \"app.botbook.io/password\"}}",
        ])
        .output();
    let Ok(ps_out) = ps else {
        return DesktopContainersStatus {
            enabled: true,
            docker_reachable: false,
            containers: Vec::new(),
        };
    };
    if !ps_out.status.success() {
        return DesktopContainersStatus {
            enabled: true,
            docker_reachable: false,
            containers: Vec::new(),
        };
    }

    // Gather live CPU/RAM/Net stats for running desktop containers
    let mut stats_map =
        std::collections::HashMap::<String, (String, String, String, String)>::new();
    if let Ok(st_out) = Command::new("docker")
        .args([
            "stats",
            "--no-stream",
            "--format",
            "{{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}\t{{.MemPerc}}\t{{.NetIO}}",
        ])
        .output()
        && st_out.status.success()
    {
        for line in String::from_utf8_lossy(&st_out.stdout).lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 5 && cols[0].starts_with(PREFIX) {
                stats_map.insert(
                    cols[0].to_owned(),
                    (
                        cols[1].to_owned(),
                        cols[2].to_owned(),
                        cols[3].to_owned(),
                        cols[4].to_owned(),
                    ),
                );
            }
        }
    }

    let mut containers = Vec::new();
    for line in String::from_utf8_lossy(&ps_out.stdout).lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 || !owns_container_name(org, cols[0]) {
            continue;
        }
        let (cpu_percent, mem_usage, mem_percent, net_io) =
            stats_map.remove(cols[0]).unwrap_or_else(|| {
                (
                    "0.00%".into(),
                    "0B / 0B".into(),
                    "0.00%".into(),
                    "0B / 0B".into(),
                )
            });
        containers.push(DesktopContainerInfo {
            name: cols[0].to_owned(),
            state: cols[1].to_owned(),
            status: cols[2].to_owned(),
            cpu_percent,
            mem_usage,
            mem_percent,
            net_io,
            url: parse_desktop_port(cols[3]),
            web_path: None,
            logs: String::new(),
            has_password: cols.get(4) == Some(&"true"),
        });
    }

    DesktopContainersStatus {
        enabled: true,
        docker_reachable: true,
        containers,
    }
}

fn desktop_storage_mount(base_dir: &str, name: &str) -> Result<String> {
    if !valid_container_name(name) {
        return Err(Error::InvalidInput);
    }
    let trimmed = base_dir.trim().trim_end_matches('/');
    if trimmed.is_empty() || !trimmed.starts_with('/') {
        return Err(Error::InvalidInput);
    }
    Ok(format!("{trimmed}/desktops/{name}"))
}

fn resolve_desktop_storage(name: &str) -> Result<(PathBuf, String)> {
    let data_dir = std::env::var(ENV_DATA_DIR)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_DATA_DIR.to_owned());
    let host_data_dir = std::env::var(ENV_HOST_DATA_DIR)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| data_dir.clone());
    let local_mount = desktop_storage_mount(&data_dir, name)?;
    let host_mount = desktop_storage_mount(&host_data_dir, name)?;
    Ok((PathBuf::from(local_mount), host_mount))
}

/// `password_for` gives the sign-in of the new desktop once its name is chosen.
pub fn create(
    org: Uuid,
    label: &str,
    cpus: u8,
    memory_mb: u32,
    port: u16,
    password_for: impl FnOnce(&str) -> Result<Secret>,
) -> Result<String> {
    if !is_enabled() {
        return Err(Error::DriverUnavailable);
    }
    if !(1..=16).contains(&cpus) || !(512..=32768).contains(&memory_mb) || port < 1024 {
        return Err(Error::InvalidInput);
    }
    let name = scoped_name(org, label)?;
    let password = password_for(&name)?;
    let (local_dir, host_mount) = resolve_desktop_storage(&name)?;
    std::fs::create_dir_all(&local_dir).map_err(|_| Error::DriverUnavailable)?;
    if is_k8s_environment() {
        k8s_create(org, &name, cpus, memory_mb, port, &host_mount, &password)?;
        return Ok(name);
    }
    let config_volume = format!("{host_mount}:/config");
    let data_volume = format!("{host_mount}:/data");
    let port_map = format!("{}:{port}:3001", bind_host());
    let organization_label = format!("app.botbook.io/organization={org}");
    let out = Command::new("docker")
        .args([
            "run",
            "--label",
            &organization_label,
            "-d",
            "--name",
            &name,
            "--cpus",
            &cpus.to_string(),
            "--memory",
            &format!("{memory_mb}m"),
            "--shm-size",
            "1g",
            "--security-opt",
            "no-new-privileges:true",
            "-p",
            &port_map,
            "-v",
            &config_volume,
            "-v",
            &data_volume,
            "-e",
            "PUID=1000",
            "-e",
            "PGID=1000",
            "-e",
            "TZ=Europe/Ljubljana",
            "--label",
            &format!("{PASSWORD_LABEL}=true"),
            "-e",
            &format!("{USER_ENV}={DESKTOP_USER}"),
            // Without a value Docker takes it from its own environment, not the process list.
            "-e",
            PASSWORD_ENV,
            DESKTOP_IMAGE,
        ])
        .env(PASSWORD_ENV, password.expose())
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(name)
}

pub fn control(org: Uuid, name: &str, action: &str, password: &Secret) -> Result<()> {
    if !owns_container_name(org, name) {
        return Err(Error::Forbidden);
    }
    if !matches!(action, "start" | "stop" | "remove" | "expose")
        || (action == "expose" && !is_k8s_environment())
    {
        return Err(Error::InvalidInput);
    }
    if !is_enabled() {
        return Err(Error::DriverUnavailable);
    }
    if !valid_container_name(name) {
        return Err(Error::InvalidInput);
    }
    if is_k8s_environment() {
        return k8s_control(org, name, action, password);
    }
    let inspection = Command::new("docker")
        .args([
            "inspect",
            "--format",
            r#"{{index .Config.Labels "app.botbook.io/organization"}}"#,
            name,
        ])
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !inspection.status.success()
        || String::from_utf8_lossy(&inspection.stdout).trim() != org.to_string()
    {
        return Err(Error::Forbidden);
    }
    let args: &[&str] = match action {
        "start" => &["start", name],
        "stop" => &["stop", name],
        "remove" => &["rm", "-f", name],
        _ => return Err(Error::InvalidInput),
    };
    let out = Command::new("docker")
        .args(args)
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers each request with the next status in `statuses` and returns the request lines.
    fn fake_api(statuses: &'static [u16]) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for status in statuses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                );
                seen.push(request_line.trim().to_owned());
            }
            seen
        });
        (base, handle)
    }

    #[test]
    fn a_failed_service_removes_the_deployment_it_belongs_to() {
        let (base_url, server) = fake_api(&[500, 200]);
        let k8s = K8sClient {
            http: reqwest::blocking::Client::new(),
            base_url,
            namespace: "botbook".to_owned(),
            token: "t".to_owned(),
        };
        let org = Uuid::new_v4();
        let name = format!("{}abc", organization_prefix(org));
        assert!(k8s_create_service_or_rollback(&k8s, org, &name, 30_001).is_err());
        let seen = server.join().unwrap();
        assert!(seen[0].starts_with("POST /api/v1/namespaces/botbook/services"));
        assert_eq!(
            seen[1],
            format!("DELETE /apis/apps/v1/namespaces/botbook/deployments/{name} HTTP/1.1")
        );
    }

    #[test]
    fn only_a_real_cluster_address_is_proxied_to() {
        let address = |ip: Value| super::cluster_ip(&json!({ "spec": { "clusterIP": ip } }));
        assert_eq!(address(json!("10.43.7.9")), "10.43.7.9".parse().ok());
        for none in [
            json!("None"),
            json!(""),
            json!("desktop.example"),
            json!(null),
        ] {
            assert_eq!(address(none), None);
        }
    }

    #[test]
    fn the_web_path_counts_only_when_it_names_this_desktop() {
        let deployment = |value: &str| {
            json!({"metadata": {"name": "botbook-desktop-a"}, "spec": {"template": {"spec": {"containers": [
                {"name": "webtop", "env": [{"name": "SUBFOLDER", "value": value}]}]}}}})
        };
        assert_eq!(
            subfolder(&deployment("/desktop/botbook-desktop-a/")).as_deref(),
            Some("/desktop/botbook-desktop-a/")
        );
        assert!(subfolder(&deployment("/desktop/botbook-desktop-b/")).is_none());
        assert!(subfolder(&json!({"metadata": {"name": "botbook-desktop-a"}})).is_none());
        let patch = expose_patch("botbook-desktop-a", &Secret::new("desk-password".into()));
        assert_eq!(
            patch["spec"]["template"]["spec"]["containers"][0]["env"][0]["value"],
            "/desktop/botbook-desktop-a/"
        );
    }

    #[test]
    fn only_botbook_desktops_without_a_service_are_restored() {
        let org = Uuid::nil();
        let own = format!("{}lost", organization_prefix(org));
        let kept = format!("{}kept", organization_prefix(org));
        let deployment = |name: &str, owner: &str| json!({"metadata": {"name": name, "labels": {"app.botbook.io/organization": owner}}});
        let deployments = json!({"items": [
            deployment(&own, &org.to_string()),
            deployment(&kept, &org.to_string()),
            deployment("botbook-desktop-foreign", &org.to_string()),
            deployment(&own, "not-an-id"),
        ]});
        let services = json!({"items": [{"metadata": {"name": kept}}]});
        assert_eq!(
            desktops_without_service(&deployments, &services),
            [(org, own)]
        );
    }

    #[test]
    fn a_desktop_gets_its_own_sign_in_and_no_cluster_credentials() {
        let password = Secret::new("desk-password".into());
        let name = "botbook-desktop-a";
        let created = desktop_deployment(Uuid::nil(), name, 2, 2048, "/data/d", &password);
        let exposed = expose_patch(name, &password);
        for deployment in [&created, &exposed] {
            assert_eq!(env_value(deployment, PASSWORD_ENV), Some("desk-password"));
            assert_eq!(env_value(deployment, USER_ENV), Some(DESKTOP_USER));
            assert_eq!(
                env_value(deployment, SUBFOLDER_ENV),
                Some("/desktop/botbook-desktop-a/")
            );
        }
        assert!(has_password(&created));
        assert!(!has_password(&json!({})));
        assert_eq!(created["spec"]["strategy"]["type"], "Recreate");
        assert_eq!(exposed["spec"]["strategy"]["type"], "Recreate");
        for deployment in [created, exposed, start_patch()] {
            assert_eq!(
                deployment["spec"]["template"]["spec"]["automountServiceAccountToken"],
                false
            );
        }
        assert_eq!(
            authorization(&password).expose(),
            "Basic Ym90Ym9vazpkZXNrLXBhc3N3b3Jk"
        );
    }

    #[test]
    fn a_desktop_service_pins_only_a_valid_node_port() {
        let org = Uuid::nil();
        let port = |node_port| {
            desktop_service(org, "botbook-desktop-a", node_port)["spec"]["ports"][0]["nodePort"]
                .clone()
        };
        assert_eq!(port(Some(31000)), 31000);
        assert!(port(Some(3001)).is_null());
        assert!(port(None).is_null());
    }

    #[test]
    fn a_desktop_reserves_less_than_its_limit() {
        let resources = desktop_resources(2, 2048);
        assert_eq!(resources["requests"]["cpu"], "250m");
        assert_eq!(resources["limits"]["cpu"], "2");
        assert_eq!(resources["limits"]["memory"], "2048Mi");
        let patch = start_patch();
        let container = &patch["spec"]["template"]["spec"]["containers"][0];
        assert_eq!(container["name"], "webtop");
        assert_eq!(container["resources"]["requests"]["cpu"], "250m");
        assert!(container["resources"].get("limits").is_none());
    }

    #[test]
    fn workload_names_bind_the_complete_organization_and_reject_foreign_control() {
        let org = Uuid::new_v4();
        let other = Uuid::new_v4();
        let name = scoped_name(org, "Development desktop").unwrap();
        assert!(name.len() <= 63);
        assert!(owns_container_name(org, &name));
        assert!(!owns_container_name(other, &name));
        let password = Secret::new("desk-password".into());
        assert!(matches!(
            control(other, &name, "remove", &password),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            control(org, "botbook-desktop-legacy", "stop", &password),
            Err(Error::Forbidden)
        ));
    }

    #[test]
    fn container_names_are_strictly_scoped_to_botbook_desktop_prefix() {
        assert!(valid_container_name("botbook-desktop-razvoj"));
        assert!(!valid_container_name("postgres"));
        assert!(!valid_container_name("botbook-desktop-"));
        assert!(!valid_container_name("botbook-desktop-a;rm -rf /"));
        assert_eq!(
            parse_desktop_port("127.0.0.1:3001->3001/tcp"),
            Some("https://127.0.0.1:3001".into())
        );
        assert_eq!(
            parse_desktop_port("0.0.0.0:3001->3001/tcp"),
            Some("https://0.0.0.0:3001".into())
        );
        assert_eq!(
            parse_desktop_port("0.0.0.0:3001->3000/tcp"),
            Some("http://0.0.0.0:3001".into())
        );
        assert_eq!(parse_desktop_port("10.0.0.5:3001->3000/tcp"), None);
        assert_eq!(
            desktop_storage_mount("/data", "botbook-desktop-razvoj").unwrap(),
            "/data/desktops/botbook-desktop-razvoj"
        );
        assert_eq!(
            desktop_storage_mount("/data/", "botbook-desktop-main").unwrap(),
            "/data/desktops/botbook-desktop-main"
        );
        assert!(desktop_storage_mount("relative/data", "botbook-desktop-main").is_err());
        assert!(desktop_storage_mount("/data", "../escape").is_err());
    }
}
