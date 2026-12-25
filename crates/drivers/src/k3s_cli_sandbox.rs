//! True Kubernetes (k3s) Per-Profile Pod Sandbox for Claude Code & Codex CLI.
//!
//! Used on Linux hosts without Landlock LSM (such as TrueNAS SCALE Dragonfish) when
//! `BOTBOOK_DESKTOP_RUNNER_ENABLED=1` and running inside k3s. Every Pod mounts ONLY that single
//! profile's directory (`/profile`), providing mount/PID/container namespace isolation with zero
//! access to `vault.key`, `store.sqlite`, or other profiles. Tasks run in the profile's warm pod
//! (see `warm`) or in a one-shot pod; sign-ins and limit reads always use one-shot pods.
//! Secrets are never placed in Pod specs or environment literals.
mod profile_fs;
mod warm;
pub use warm::{keep_warm, stop_sandboxes};

use crate::DriverResponse;
use crate::limits::{self, LimitsReport, LimitsState};
use botbook_core::collaboration::WebAccess;
use botbook_core::log::{Level, emit};
use botbook_core::{DriverKind, Error, Result, Secret, Uuid, usage::TokenUsage};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const K8S_TOKEN_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/token";
const K8S_CA_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/ca.crt";
const K8S_NS_PATH: &str = "/var/run/secrets/kubernetes.io/serviceaccount/namespace";
const DEFAULT_IMAGE: &str = "ghcr.io/weblj-si/botbook:latest";
const MAX_OUTPUT_BYTES: usize = 256 * 1024;
/// Claude's transcript repeats the answer piece by piece; the answer itself keeps the smaller limit.
const MAX_STREAM_BYTES: usize = 4 * 1024 * 1024;
/// The longest one-shot pod is a sign-in (10 minutes). `claude auth login` can outlive its input,
/// and a pod which never ends keeps TrueNAS waiting to stop the app, so the cluster enforces this.
const ONE_SHOT_SECONDS: u64 = 660;

pub fn is_available() -> bool {
    crate::desktop_containers::is_enabled()
        && Path::new(K8S_TOKEN_PATH).is_file()
        && Path::new(K8S_NS_PATH).is_file()
}

fn k8s_client() -> Option<(reqwest::blocking::Client, String, String, String)> {
    let token = fs::read_to_string(K8S_TOKEN_PATH).ok()?.trim().to_owned();
    let namespace = fs::read_to_string(K8S_NS_PATH).ok()?.trim().to_owned();
    let ca_pem = fs::read(K8S_CA_PATH).ok()?;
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

fn host_profile_dir(org_id: Uuid, profile_id: Uuid) -> Result<String> {
    let host_base = std::env::var("BOTBOOK_HOST_DATA_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::env::var("DATA_DIR")
                .ok()
                .filter(|v| !v.trim().is_empty())
        })
        .unwrap_or_else(|| "/data".to_owned());
    let trimmed = host_base.trim().trim_end_matches('/');
    if !trimmed.starts_with('/') {
        return Err(Error::InvalidInput);
    }
    Ok(format!(
        "{trimmed}/organizations/{org_id}/profiles/{profile_id}"
    ))
}

fn profile_image() -> String {
    std::env::var("BOTBOOK_CLI_SANDBOX_IMAGE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_IMAGE.to_owned())
}

fn spawn_profile_pod(
    pod_name: &str,
    org_id: Uuid,
    profile_id: Uuid,
    script: &str,
    extra_env: Vec<Value>,
) -> Result<()> {
    spawn_pod(
        pod_name,
        org_id,
        profile_id,
        script,
        extra_env,
        Some(ONE_SHOT_SECONDS),
    )
}

/// Sandbox pods reach DNS and public addresses only.
fn egress_policy() -> Value {
    json!({
        "apiVersion": "networking.k8s.io/v1",
        "kind": "NetworkPolicy",
        "metadata": { "name": "botbook-cli-sandbox-egress" },
        "spec": {
            "podSelector": { "matchLabels": { "app.botbook.io/cli-sandbox": "true" } },
            "policyTypes": ["Egress"],
            "egress": [
                { "ports": [{ "protocol": "UDP", "port": 53 }, { "protocol": "TCP", "port": 53 }] },
                { "to": [
                    { "ipBlock": { "cidr": "0.0.0.0/0", "except": [
                        "10.0.0.0/8", "100.64.0.0/10", "127.0.0.0/8",
                        "169.254.0.0/16", "172.16.0.0/12", "192.168.0.0/16"
                    ] } },
                    { "ipBlock": { "cidr": "::/0", "except": ["fc00::/7", "fe80::/10"] } }
                ] }
            ]
        }
    })
}

/// True once the cluster holds the rule. A rule of that name which exists is the operator's.
fn ensure_egress_policy() -> bool {
    let Some((http, base, ns, token)) = k8s_client() else {
        return false;
    };
    let policies = format!("{base}/apis/networking.k8s.io/v1/namespaces/{ns}/networkpolicies");
    // Read first, so a rule applied by hand counts without the right to create one.
    let found = http
        .get(format!("{policies}/botbook-cli-sandbox-egress"))
        .bearer_auth(&token)
        .send()
        .is_ok_and(|response| response.status().is_success());
    found
        || http
            .post(&policies)
            .bearer_auth(&token)
            .json(&egress_policy())
            .send()
            .is_ok_and(|response| response.status().is_success())
}

/// Page reading stays only while the rule against private addresses is confirmed.
fn pod_web_access(web: WebAccess, confirmed: impl FnOnce() -> bool) -> WebAccess {
    if web == WebAccess::Full && !confirmed() {
        emit(Level::Warn, "cli_sandbox_page_reading_off", json!({}));
        return WebAccess::Search;
    }
    web
}

fn spawn_pod(
    pod_name: &str,
    org_id: Uuid,
    profile_id: Uuid,
    script: &str,
    extra_env: Vec<Value>,
    deadline_seconds: Option<u64>,
) -> Result<()> {
    let (http, base, ns, token) = k8s_client().ok_or(Error::DriverUnavailable)?;
    let host_dir = host_profile_dir(org_id, profile_id)?;
    #[cfg(unix)]
    let (puid, pgid) = (
        i64::from(nix::unistd::geteuid().as_raw()),
        i64::from(nix::unistd::getegid().as_raw()),
    );
    #[cfg(not(unix))]
    let (puid, pgid) = (
        std::env::var("PUID")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(568i64),
        std::env::var("PGID")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(568i64),
    );

    let mut env = vec![
        json!({ "name": "HOME", "value": "/profile/home" }),
        json!({ "name": "XDG_CONFIG_HOME", "value": "/profile/config" }),
        json!({ "name": "XDG_CACHE_HOME", "value": "/profile/workspace/.cache" }),
        json!({ "name": "CLAUDE_CONFIG_DIR", "value": "/profile/config" }),
        json!({ "name": "CODEX_HOME", "value": "/profile/config" }),
        json!({ "name": "TMPDIR", "value": "/profile/workspace/.tmp" }),
    ];
    env.extend(extra_env);

    let mut pod = json!({
        "apiVersion": "v1",
        "kind": "Pod",
        "metadata": {
            "name": pod_name,
            "labels": {
                "app.botbook.io/cli-sandbox": "true",
                "app.botbook.io/profile": profile_id.to_string()
            }
        },
        "spec": {
            "restartPolicy": "Never",
            "automountServiceAccountToken": false,
            "securityContext": {
                "runAsUser": puid,
                "runAsGroup": pgid
            },
            "containers": [{
                "name": "cli",
                "image": profile_image(),
                "imagePullPolicy": "IfNotPresent",
                "command": ["sh", "-c", script],
                "env": env,
                "securityContext": {
                    "allowPrivilegeEscalation": false
                },
                "resources": {
                    // Without explicit requests Kubernetes reserves the whole limit, and a few
                    // waiting sandboxes then block each other on a small host.
                    "requests": {
                        "cpu": "100m",
                        "memory": "256Mi"
                    },
                    "limits": {
                        "cpu": "2",
                        "memory": "2Gi"
                    }
                },
                "volumeMounts": [{
                    "name": "profile-data",
                    "mountPath": "/profile"
                }]
            }],
            "volumes": [{
                "name": "profile-data",
                "hostPath": {
                    "path": host_dir,
                    "type": "DirectoryOrCreate"
                }
            }]
        }
    });
    if let Some(seconds) = deadline_seconds {
        pod["spec"]["activeDeadlineSeconds"] = json!(seconds);
    }
    let resp = http
        .post(format!("{base}/api/v1/namespaces/{ns}/pods"))
        .bearer_auth(&token)
        .json(&pod)
        .send()
        .map_err(|err| {
            eprintln!(
                "{} botbook k3s_cli_sandbox pod create transport error: pod={pod_name} err={err}",
                utc_stamp()
            );
            Error::DriverUnavailable
        })?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        let short_body: String = body.chars().take(200).collect();
        eprintln!(
            "{} botbook k3s_cli_sandbox pod create HTTP {status}: pod={pod_name} msg={short_body}",
            utc_stamp()
        );
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

fn pod_phase_and_reason(pod_name: &str) -> (Option<String>, Option<String>) {
    pod_status(pod_name).unwrap_or((None, None))
}

/// A pod being waited for which no longer exists has ended; it will never report a phase.
fn awaited_pod_status(pod_name: &str) -> (Option<String>, Option<String>) {
    pod_status(pod_name).unwrap_or_else(|| {
        (
            Some("Failed".to_owned()),
            Some("pod no longer exists".to_owned()),
        )
    })
}

/// Polls a sandbox until it ends or the time is up; `Ok(true)` means it succeeded. A stopping
/// server ends the wait at once, so a sandbox never holds up the shutdown.
fn wait_for_end(
    timeout: Duration,
    stopping: impl Fn() -> bool,
    mut phase: impl FnMut() -> Option<String>,
) -> Result<bool> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match phase().as_deref() {
            Some("Succeeded") => return Ok(true),
            _ if stopping() => return Err(Error::ServiceStopping),
            Some("Failed") => return Ok(false),
            _ => std::thread::sleep(Duration::from_millis(600)),
        }
    }
    Ok(false)
}

/// `None` only when the cluster says the pod does not exist; unreadable answers have no phase.
fn pod_status(pod_name: &str) -> Option<(Option<String>, Option<String>)> {
    let unknown = Some((None, None));
    let Some((http, base, ns, token)) = k8s_client() else {
        return unknown;
    };
    let Ok(resp) = http
        .get(format!("{base}/api/v1/namespaces/{ns}/pods/{pod_name}"))
        .bearer_auth(&token)
        .send()
    else {
        return unknown;
    };
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return None;
    }
    if !resp.status().is_success() {
        return unknown;
    }
    let Ok(val) = resp.json::<Value>() else {
        return unknown;
    };
    let phase = val
        .pointer("/status/phase")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut reason = None;
    if let Some(cs) = val.pointer("/status/containerStatuses/0") {
        if let Some(w) = cs.pointer("/state/waiting") {
            let r = w.get("reason").and_then(Value::as_str).unwrap_or("");
            let m = w.get("message").and_then(Value::as_str).unwrap_or("");
            if !r.is_empty() {
                reason = Some(redact_error_preview(&format!("{r}: {m}")));
            }
        } else if let Some(t) = cs.pointer("/state/terminated") {
            let r = t.get("reason").and_then(Value::as_str).unwrap_or("");
            let code = t.get("exitCode").and_then(Value::as_i64).unwrap_or(0);
            let m = t.get("message").and_then(Value::as_str).unwrap_or("");
            if code != 0 || !r.is_empty() {
                reason = Some(redact_error_preview(&format!("{r} (exit {code}) {m}")));
            }
        }
    }
    if reason.is_none() && phase.as_deref() == Some("Pending") {
        reason = val
            .pointer("/status/conditions")
            .and_then(Value::as_array)
            .and_then(|all| all.iter().find(|c| c["status"] == "False"))
            .and_then(|c| c["message"].as_str())
            .map(redact_error_preview);
    }
    Some((phase, reason))
}

fn pod_names(list: &Value) -> Vec<String> {
    list["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pod| pod["metadata"]["name"].as_str().map(str::to_owned))
        .collect()
}

/// Removes every CLI sandbox pod. None of them can be reached once their server has gone.
fn delete_sandbox_pods() {
    let Some((http, base, ns, token)) = k8s_client() else {
        return;
    };
    let list = http
        .get(format!(
            "{base}/api/v1/namespaces/{ns}/pods?labelSelector=app.botbook.io%2Fcli-sandbox%3Dtrue"
        ))
        .bearer_auth(&token)
        .send()
        .ok()
        .filter(|response| response.status().is_success())
        .and_then(|response| response.json::<Value>().ok());
    let Some(list) = list else {
        emit(Level::Warn, "cli_sandbox_cleanup_failed", json!({}));
        return;
    };
    let names = pod_names(&list);
    for name in &names {
        delete_pod(name);
    }
    emit(
        Level::Info,
        "cli_sandbox_cleanup",
        json!({ "pods": names.len() }),
    );
}

pub fn delete_pod(pod_name: &str) {
    if let Some((http, base, ns, token)) = k8s_client() {
        let _ = http
            .delete(format!(
                "{base}/api/v1/namespaces/{ns}/pods/{pod_name}?gracePeriodSeconds=0"
            ))
            .bearer_auth(&token)
            .send();
    }
}

fn write_secret_file(path: &Path, trimmed: &str) -> Result<()> {
    profile_fs::write(path, trimmed.as_bytes())
        .and_then(|file| file.sync_all())
        .map_err(|_| Error::Storage)
}

/// Stores a Claude subscription token (`claude setup-token` -> `sk-ant-oat…`) strictly inside the
/// owning profile's isolated config directory (mode 0600). A billed API key belongs to an endpoint
/// profile and is refused.
pub fn save_claude_token(config_dir: &Path, token: &Secret) -> Result<()> {
    let trimmed = token.expose().trim();
    if trimmed.len() < 16
        || trimmed.len() > 4096
        || !trimmed.bytes().all(|b| b.is_ascii_graphic())
        || !trimmed.starts_with("sk-ant-oat")
    {
        return Err(Error::InvalidInput);
    }
    fs::create_dir_all(config_dir).map_err(|_| Error::Storage)?;
    write_secret_file(&config_dir.join(".claude_token"), trimmed)
}

/// Saved API keys are retained for explicit reconfiguration, but never authorize CLI billing.
/// Paid API execution belongs to an endpoint profile with profile and route consent.
pub fn ensure_subscription_credentials(kind: DriverKind, config_dir: &Path) -> Result<()> {
    let api_only = match kind {
        DriverKind::CodexCli => config_dir.join(".openai_api_key").exists(),
        DriverKind::AntigravityCli => config_dir.join(".google_api_key").exists(),
        DriverKind::ClaudeCli => {
            use std::io::Read;
            match profile_fs::reader(&config_dir.join(".claude_token")) {
                Ok(file) => {
                    let mut prefix = Vec::new();
                    file.take(64)
                        .read_to_end(&mut prefix)
                        .map_err(|_| Error::Forbidden)?;
                    String::from_utf8_lossy(&prefix)
                        .trim_start()
                        .starts_with("sk-ant-api")
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                Err(_) => return Err(Error::Forbidden),
            }
        }
        _ => false,
    };
    if api_only {
        Err(Error::Forbidden)
    } else {
        Ok(())
    }
}

pub fn has_saved_credentials(kind: DriverKind, home_dir: &Path, config_dir: &Path) -> bool {
    // The same rule as for running a task, so a profile never looks usable when it is refused.
    ensure_subscription_credentials(kind, config_dir).is_ok()
        && match kind {
            DriverKind::ClaudeCli => {
                config_dir.join(".claude_token").is_file()
                    || config_dir.join(".credentials.json").is_file()
                    || home_dir.join(".claude/.credentials.json").is_file()
            }
            DriverKind::CodexCli => {
                config_dir.join("auth.json").is_file()
                    || home_dir.join(".codex/auth.json").is_file()
            }
            // The k3s sandbox runs no Antigravity task.
            _ => false,
        }
}

/// Starts an isolated k3s Pod running `codex login --device-auth`, writing login prompt output
/// into `/profile/workspace/.botbook_login.log` so Botbook can read the URL & Device Code without
/// needing Kubernetes `pods/log` RBAC.
pub fn start_codex_device_login(
    org_id: Uuid,
    profile_id: Uuid,
    workspace_dir: &Path,
) -> Result<(String, PathBuf)> {
    fs::create_dir_all(workspace_dir).map_err(|_| Error::Storage)?;
    let (pod_name, log_name) = login_names();
    let log_path = workspace_dir.join(&log_name);
    let script = codex_login_script(&log_name);
    spawn_profile_pod(&pod_name, org_id, profile_id, &script, Vec::new())?;
    Ok((pod_name, log_path))
}

/// A successful sign-in drops an API key saved by an earlier version, which would keep refusing
/// every task.
fn codex_login_script(log_name: &str) -> String {
    format!(
        "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache && cd /profile/workspace \
         && codex login --device-auth > {log_name} 2>&1 && rm -f /profile/config/.openai_api_key"
    )
}

/// Every sign-in gets its own files: two waiting pods must never read each other's code.
fn login_names() -> (String, String) {
    let short = Uuid::new_v4().simple().to_string()[..10].to_owned();
    (
        format!("botbook-login-{short}"),
        format!(".botbook_login_{short}.log"),
    )
}

const LOGIN_CODE_EXTENSION: &str = "code";

/// Stops a sign-in which is finished or replaced and removes its files.
pub fn discard_login(pod_name: Option<&str>, log_path: Option<&Path>) {
    if let Some(pod) = pod_name {
        delete_pod(pod);
    }
    if let Some(log) = log_path {
        let _ = profile_fs::remove(log);
        let _ = profile_fs::remove(&log.with_extension(LOGIN_CODE_EXTENSION));
    }
}

/// Starts `claude auth login`, which prints a sign-in URL and reads the resulting code from stdin.
/// Unlike a pasted `setup-token`, this sign-in refreshes itself and may read subscription limits.
pub fn start_claude_login(
    org_id: Uuid,
    profile_id: Uuid,
    workspace_dir: &Path,
) -> Result<(String, PathBuf)> {
    fs::create_dir_all(workspace_dir).map_err(|_| Error::Storage)?;
    let (pod_name, log_name) = login_names();
    let log_path = workspace_dir.join(&log_name);
    spawn_profile_pod(
        &pod_name,
        org_id,
        profile_id,
        &claude_login_script(&log_name),
        Vec::new(),
    )?;
    Ok((pod_name, log_path))
}

/// The pod itself drops an older pasted token once the sign-in succeeded, so this does not depend
/// on someone still watching the sign-in dialog.
fn claude_login_script(log_name: &str) -> String {
    let code_file = Path::new(log_name).with_extension(LOGIN_CODE_EXTENSION);
    let code_file = code_file.display();
    format!(
        "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache && cd /profile/workspace; \
         (i=0; while [ ! -s {code_file} ] && [ $i -lt 600 ]; do i=$((i+1)); sleep 1; done; cat {code_file} 2>/dev/null; rm -f {code_file}) \
         | claude auth login --claudeai > {log_name} 2>&1 \
         && [ -s /profile/config/.credentials.json ] && rm -f /profile/config/.claude_token"
    )
}

/// Hands the code the user copied from the sign-in page to the waiting login pod.
pub fn submit_claude_login_code(log_path: &Path, code: &Secret) -> Result<()> {
    let code = code.expose().trim();
    if code.len() < 8 || code.len() > 2048 || !code.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::InvalidInput);
    }
    write_secret_file(
        &log_path.with_extension(LOGIN_CODE_EXTENSION),
        &format!("{code}\n"),
    )
}

/// URL of the pending Claude sign-in, the pod phase and why the pod is waiting or ended.
pub fn poll_claude_login(
    pod_name: &str,
    log_path: &Path,
) -> (Option<String>, Option<String>, Option<String>) {
    let text = strip_ansi(&read_log(log_path));
    let url = extract_https_url(&text).filter(|url| is_claude_sign_in_url(url));
    let (phase, reason) = pod_phase_and_reason(pod_name);
    (url, phase, reason)
}

/// The CLI's own failure message from a sign-in transcript, without links or long tokens.
pub fn login_failure(log_path: &Path) -> Option<String> {
    let text = strip_ansi(&read_log(log_path));
    let line = text[text.rfind("Login failed")?..].lines().next()?;
    let without_links = line
        .split_whitespace()
        .filter(|word| !word.contains("://"))
        .collect::<Vec<_>>()
        .join(" ");
    Some(
        redact_error_preview(&without_links)
            .chars()
            .take(200)
            .collect(),
    )
}

fn is_claude_sign_in_url(url: &str) -> bool {
    [
        "https://claude.com/",
        "https://claude.ai/",
        "https://platform.claude.com/",
        "https://console.anthropic.com/",
    ]
    .iter()
    .any(|origin| url.starts_with(origin))
}

/// After a successful `claude auth login`, a previously pasted token must not take precedence.
pub fn forget_claude_token(config_dir: &Path) -> Result<()> {
    match profile_fs::remove(&config_dir.join(".claude_token")) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(Error::Storage),
        _ => Ok(()),
    }
}

/// Asks the profile's own CLI for its subscription limits. No model request is made.
pub fn read_limits(
    org_id: Uuid,
    profile_id: Uuid,
    kind: DriverKind,
    config_dir: &Path,
    workspace_dir: &Path,
) -> Result<LimitsReport> {
    if !is_available() {
        return Err(Error::SandboxUnavailable);
    }
    let signed_in_fully = match kind {
        DriverKind::ClaudeCli => {
            if config_dir.join(".claude_token").is_file() {
                return Ok(LimitsReport::empty(LimitsState::LoginWithoutLimits));
            }
            config_dir.join(".credentials.json").is_file()
        }
        DriverKind::CodexCli => config_dir.join("auth.json").is_file(),
        _ => return Err(Error::InvalidInput),
    };
    if !signed_in_fully {
        return Ok(LimitsReport::empty(LimitsState::LoginRequired));
    }
    fs::create_dir_all(workspace_dir).map_err(|_| Error::Storage)?;
    let short = Uuid::new_v4().simple().to_string()[..10].to_owned();
    let out_file = format!(".botbook_limits_{short}.txt");
    let command = if kind == DriverKind::ClaudeCli {
        "claude --print --no-session-persistence --strict-mcp-config --mcp-config '{\"mcpServers\":{}}' --setting-sources '' /usage < /dev/null".to_owned()
    } else {
        // The server stops when stdin closes, so keep it open while it answers.
        concat!(
            "(printf '%s\\n' ",
            "'{\"id\":1,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"botbook\",\"version\":\"1\"}}}' ",
            "'{\"method\":\"initialized\"}' ",
            "'{\"id\":2,\"method\":\"account/rateLimits/read\"}'; sleep 12) ",
            "| codex app-server -c 'cli_auth_credentials_store=\"file\"'"
        )
        .to_owned()
    };
    let script = format!(
        "mkdir -p /profile/home /profile/workspace/.tmp /profile/workspace/.cache && cd /profile/workspace; {command} > {out_file} 2>&1"
    );
    let pod_name = format!("botbook-limits-{short}");
    spawn_profile_pod(&pod_name, org_id, profile_id, &script, Vec::new())?;
    let ended = wait_for_end(Duration::from_secs(60), warm::stopping, || {
        awaited_pod_status(&pod_name).0
    });
    delete_pod(&pod_name);
    let out_path = workspace_dir.join(&out_file);
    let output = read_bounded_output(&out_path, 64 * 1024).unwrap_or_default();
    let _ = profile_fs::remove(&out_path);
    ended?;
    let output = String::from_utf8_lossy(&output);
    let report = if kind == DriverKind::ClaudeCli {
        limits::parse_claude_usage(&output)
    } else {
        limits::parse_codex_rate_limits(&output)
    };
    emit(
        Level::Info,
        "provider_limits_read",
        json!({
            "profile_id": profile_id,
            "state": report.state,
            "windows": report.windows.len(),
            "output_bytes": output.len(),
        }),
    );
    Ok(report)
}

pub fn poll_codex_device_login(
    pod_name: &str,
    log_path: &Path,
) -> (Option<String>, Option<String>, Option<String>) {
    let stripped = strip_ansi(&read_log(log_path));
    let url = extract_https_url(&stripped);
    let code = extract_device_code(&stripped);
    let (phase, reason) = pod_phase_and_reason(pod_name);
    if phase.as_deref() == Some("Failed") {
        let log_hint = redact_error_preview(&stripped);
        eprintln!(
            "{} botbook codex device login pod failed: pod={pod_name} reason={reason:?} log={log_hint}",
            utc_stamp()
        );
    }
    (url, code, phase)
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            let _ = chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn extract_https_url(text: &str) -> Option<String> {
    for tok in text.split_whitespace() {
        let cleaned =
            tok.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | ',' | '.' | '"' | '\''));
        if cleaned.starts_with("https://") && cleaned.len() <= 2048 {
            return Some(cleaned.to_owned());
        }
    }
    None
}

fn extract_device_code(text: &str) -> Option<String> {
    for tok in text.split_whitespace() {
        let cleaned = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if cleaned.len() == 9
            && cleaned.as_bytes()[4] == b'-'
            && cleaned[..4]
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && cleaned[5..]
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Some(cleaned.to_owned());
        }
    }
    None
}

/// Live progress parsed from an executing CLI sandbox pod (thinking, tools, files).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveCliProgress {
    pub phase: String,
    pub thinking: String,
    pub tools: Vec<String>,
    pub files: Vec<String>,
    /// The answer written so far.
    pub answer: String,
    /// What the model has done, in order.
    pub steps: Vec<String>,
}

const SHOWN_THINKING: usize = 6000;
const SHOWN_STEPS: usize = 40;

/// Keeps the end of a growing text, cut on a character boundary.
fn keep_tail(text: &mut String, limit: usize) {
    if text.len() > limit {
        let skip = text.len() - limit;
        let cut = text
            .char_indices()
            .find(|(index, _)| *index >= skip)
            .map_or(0, |(index, _)| index);
        text.drain(..cut);
    }
}

impl LiveCliProgress {
    fn note(&mut self, phase: String) {
        if self.steps.last() != Some(&phase) && self.steps.len() < SHOWN_STEPS {
            self.steps.push(phase.clone());
        }
        self.phase = phase;
    }
}

/// Redacts token-like substrings and trims raw CLI stderr/error strings for safe display/logging.
pub fn redact_error_preview(raw: &str) -> String {
    let truncated: String = raw.chars().take(512).collect();
    truncated
        .split_whitespace()
        .map(|w| {
            if w.starts_with("sk-")
                || w.starts_with("Bearer")
                || w.contains("token=")
                || w.len() > 56
            {
                "[REDACTED]"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn login_expired() -> (Error, Option<String>) {
    (
        Error::ProviderLoginRequired,
        Some(
            "Prijava ponudnika je potekla ali je bila preklicana. Odpri Modeli & Profili in profil znova poveži."
                .to_owned(),
        ),
    )
}

fn push_unique_capped(list: &mut Vec<String>, item: String, max_len: usize) {
    let trimmed = item.trim();
    if trimmed.is_empty() || list.len() >= max_len {
        return;
    }
    if !list.iter().any(|existing| existing == trimmed) {
        list.push(trimmed.to_owned());
    }
}

fn short_file_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= 64 {
        return trimmed.to_owned();
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| trimmed.chars().take(64).collect())
}

fn parse_usage_obj(u: &Value) -> TokenUsage {
    let count = |key: &str| u.get(key).and_then(Value::as_u64).unwrap_or(0);
    // Claude reports cache reads and writes outside `input_tokens`; ours is the total with the
    // cache hits as a subset. SQLite integers are signed.
    let cached_input = count("cache_read_input_tokens").min(i64::MAX as u64);
    let input = count("input_tokens")
        .saturating_add(count("cache_creation_input_tokens"))
        .saturating_add(cached_input)
        .min(i64::MAX as u64);
    TokenUsage {
        input,
        cached_input,
        output: count("output_tokens").min(i64::MAX as u64),
    }
}

fn parse_claude_json_output(raw: &str) -> Option<DriverResponse> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: Value = serde_json::from_str(trimmed).ok()?;
    let answer = val
        .get("result")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let usage = val.get("usage").map(parse_usage_obj);
    Some(DriverResponse { answer, usage })
}

/// Parses Claude Code `--output-format stream-json --verbose` NDJSON output (and falls back to
/// single-object JSON) into live progress (thinking, tools, files), optional final response,
/// and optional redacted error string.
pub fn parse_claude_stream_output(
    raw: &str,
) -> (LiveCliProgress, Option<DriverResponse>, Option<String>) {
    let mut progress = LiveCliProgress::default();
    let mut final_response: Option<DriverResponse> = None;
    let mut stream_error: Option<String> = None;
    let mut fallback_text = String::new();
    let mut last_usage: Option<TokenUsage> = None;
    // Text of the block still arriving; the complete message replaces it.
    let (mut arriving_text, mut arriving_thinking) = (String::new(), String::new());

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        match ev_type {
            "system" => {
                if progress.phase.is_empty() {
                    progress.phase = "Povezujem s Claude...".to_owned();
                }
            }
            "stream_event" => match val.pointer("/event/delta/type").and_then(Value::as_str) {
                Some("text_delta") => {
                    if let Some(text) = val.pointer("/event/delta/text").and_then(Value::as_str) {
                        arriving_text.push_str(text);
                        progress.note("Pišem odgovor...".to_owned());
                    }
                }
                Some("thinking_delta") => {
                    if let Some(text) = val.pointer("/event/delta/thinking").and_then(Value::as_str)
                    {
                        arriving_thinking.push_str(text);
                        progress.note("Razmišljam...".to_owned());
                    }
                }
                _ => {}
            },
            "assistant" => {
                for call in crate::cli_protocol::web_calls(&val) {
                    progress.note(call);
                }
                arriving_text.clear();
                arriving_thinking.clear();
                if let Some(u) = val.pointer("/message/usage") {
                    last_usage = Some(parse_usage_obj(u));
                }
                if let Some(items) = val.pointer("/message/content").and_then(Value::as_array) {
                    for item in items {
                        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
                        match kind {
                            "thinking" => {
                                if let Some(t) = item.get("thinking").and_then(Value::as_str) {
                                    let t = t.trim();
                                    if !t.is_empty() {
                                        if !progress.thinking.is_empty() {
                                            progress.thinking.push_str("\n\n");
                                        }
                                        progress.thinking.push_str(t);
                                        keep_tail(&mut progress.thinking, SHOWN_THINKING);
                                        progress.note("Razmišljam...".to_owned());
                                    }
                                }
                            }
                            "tool_use" => {
                                let tool_name = item
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Tool")
                                    .to_owned();
                                push_unique_capped(&mut progress.tools, tool_name.clone(), 12);
                                let mut file_found = None;
                                if let Some(inp) = item.get("input").and_then(Value::as_object) {
                                    for key in ["file_path", "path", "notebook_path", "pattern"] {
                                        if let Some(v) = inp.get(key).and_then(Value::as_str) {
                                            let label = short_file_label(v);
                                            if !label.is_empty() {
                                                push_unique_capped(
                                                    &mut progress.files,
                                                    label.clone(),
                                                    16,
                                                );
                                                if file_found.is_none() {
                                                    file_found = Some(label);
                                                }
                                            }
                                        }
                                    }
                                }
                                progress.note(match file_found {
                                    Some(f) => format!("{tool_name}: {f}"),
                                    None => format!("Uporabljam {tool_name}..."),
                                });
                            }
                            "text" => {
                                if let Some(t) = item.get("text").and_then(Value::as_str) {
                                    let t = t.trim();
                                    if !t.is_empty() {
                                        fallback_text = t.to_owned();
                                        if !progress.answer.is_empty() {
                                            progress.answer.push_str("\n\n");
                                        }
                                        progress.answer.push_str(t);
                                        progress.note("Pišem odgovor...".to_owned());
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            "result" => {
                let is_err = val
                    .get("is_error")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(u) = val.get("usage") {
                    last_usage = Some(parse_usage_obj(u));
                }
                let result_text = val
                    .get("result")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if is_err {
                    let err_msg = if !result_text.is_empty() {
                        redact_error_preview(result_text)
                    } else {
                        "Claude CLI vrnil napako.".to_owned()
                    };
                    stream_error = Some(err_msg);
                } else if !result_text.is_empty() {
                    final_response = Some(DriverResponse {
                        answer: result_text.to_owned(),
                        usage: last_usage,
                    });
                }
            }
            _ => {}
        }
    }

    progress.answer.push_str(&arriving_text);
    progress.thinking.push_str(&arriving_thinking);
    keep_tail(&mut progress.thinking, SHOWN_THINKING);

    if final_response.is_none() && stream_error.is_none() {
        if let Some(single) = parse_claude_json_output(raw) {
            final_response = Some(single);
        } else if !fallback_text.is_empty() {
            final_response = Some(DriverResponse {
                answer: fallback_text,
                usage: last_usage,
            });
        }
    }

    (progress, final_response, stream_error)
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

fn safe_model_arg(model: Option<&str>) -> Option<&str> {
    let m = model?.trim();
    if !m.is_empty()
        && m.len() <= 120
        && m.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'))
    {
        Some(m)
    } else {
        None
    }
}

/// Reuse the pinned native CLI restrictions for the alternate pod transport.
fn pod_cli_arguments(kind: DriverKind, web: WebAccess) -> Result<String> {
    let mut arguments = crate::cli_runner::arguments(kind, web)?;
    match kind {
        DriverKind::ClaudeCli => {
            if let Some(index) = arguments.iter().position(|arg| *arg == "--output-format") {
                arguments[index + 1] = "stream-json";
            }
            arguments.push("--verbose");
            // Same tokens; the answer and thinking arrive while they are written.
            arguments.push("--include-partial-messages");
        }
        DriverKind::CodexCli => {
            // The pod adapter consumes the final plain-text answer, not the native JSON decoder.
            arguments.retain(|arg| !matches!(*arg, "exec" | "--json" | "-"));
        }
        _ => return Err(Error::DriverUnavailable),
    }
    Ok(arguments
        .iter()
        .map(|arg| format!("'{}'", arg.replace('\'', "'\"'\"'")))
        .collect::<Vec<_>>()
        .join(" "))
}

/// The warm pod has a fixed environment, so a job exports its own variables.
fn job_exports(env: &[Value]) -> String {
    env.iter()
        .filter_map(|entry| {
            let (name, value) = (entry["name"].as_str()?, entry["value"].as_str()?);
            Some(format!(
                "export {name}='{}'\n",
                value.replace('\'', "'\"'\"'")
            ))
        })
        .collect()
}

/// Reject overflow while reading, rather than allocating an entire provider-created file.
fn read_bounded_output(path: &Path, limit: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = profile_fs::reader(path).map_err(|_| Error::DriverUnavailable)?;
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::DriverUnavailable)?;
    if bytes.len() > limit {
        return Err(Error::DriverUnavailable);
    }
    Ok(bytes)
}

/// A sign-in transcript; empty until the pod writes it, or if it is not a small plain file.
fn read_log(path: &Path) -> String {
    read_bounded_output(path, MAX_OUTPUT_BYTES)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// Executes a single-turn Claude Code or Codex CLI task inside an isolated per-profile k3s Pod,
/// honoring the configured agent `effort` level (`low` | `medium` | `high` | `max`) and `model`.
pub fn run_task(
    org_id: Uuid,
    profile_id: Uuid,
    kind: DriverKind,
    workspace_dir: &Path,
    prompt: &str,
    effort: Option<&str>,
    model: Option<&str>,
) -> Result<DriverResponse> {
    run_task_with_progress(
        org_id,
        profile_id,
        kind,
        workspace_dir,
        prompt,
        effort,
        model,
        WebAccess::Off,
        |_| {},
    )
    .map_err(|(err, _)| err)
}

/// Executes a single-turn Claude Code or Codex CLI task inside an isolated per-profile k3s Pod,
/// invoking `on_progress` as thinking/tools/files stream in, and returning a redacted error hint
/// alongside the typed error if the pod fails.
#[allow(clippy::too_many_arguments)]
pub fn run_task_with_progress<F>(
    org_id: Uuid,
    profile_id: Uuid,
    kind: DriverKind,
    workspace_dir: &Path,
    prompt: &str,
    effort: Option<&str>,
    model: Option<&str>,
    web: WebAccess,
    mut on_progress: F,
) -> std::result::Result<DriverResponse, (Error, Option<String>)>
where
    F: FnMut(&LiveCliProgress),
{
    if !is_available() {
        return Err((
            Error::SandboxUnavailable,
            Some("k3s CLI sandbox ni na voljo.".to_owned()),
        ));
    }
    let config_dir = workspace_dir
        .parent()
        .map(|p| p.join("config"))
        .unwrap_or_else(|| workspace_dir.to_path_buf());

    // Subscription CLI profiles must never silently execute billed API calls.
    ensure_subscription_credentials(kind, &config_dir).map_err(|error| (error, None))?;

    fs::create_dir_all(workspace_dir).map_err(|_| (Error::Storage, None))?;
    let run_id = Uuid::new_v4().simple().to_string();
    let short = &run_id[..10];
    let pod_name = format!("botbook-cli-{short}");
    let prompt_file = format!(".botbook_prompt_{short}.txt");
    let out_file = format!(".botbook_out_{short}.txt");
    let err_file = format!(".botbook_err_{short}.txt");

    let local_prompt = workspace_dir.join(&prompt_file);
    let local_out = workspace_dir.join(&out_file);
    let local_err = workspace_dir.join(&err_file);
    profile_fs::write(&local_prompt, prompt.as_bytes()).map_err(|_| (Error::Storage, None))?;

    let eff = match effort.map(str::trim) {
        Some("low") => "low",
        Some("high") => "high",
        Some("max") => "max",
        _ => "medium",
    };

    let model_flag_claude = safe_model_arg(model)
        .map(|m| format!("--model \"{m}\" "))
        .unwrap_or_default();
    let model_flag_codex = safe_model_arg(model)
        .map(|m| format!("-m \"{m}\" "))
        .unwrap_or_default();

    // Page reading in a pod needs the rule which keeps it off private addresses.
    let web = pod_web_access(web, ensure_egress_policy);
    let cli_arguments = pod_cli_arguments(kind, web).map_err(|error| (error, None))?;
    let (script, extra_env) = match kind {
        DriverKind::ClaudeCli => (
            format!(
                "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache && cd /profile/workspace; \
                 if [ -f /profile/config/.claude_token ]; then \
                   TOK=\"$(cat /profile/config/.claude_token)\"; \
                   case \"$TOK\" in sk-ant-oat*) export CLAUDE_CODE_OAUTH_TOKEN=\"$TOK\";; esac; \
                 fi; \
                 claude {model_flag_claude}{cli_arguments} < /profile/workspace/{prompt_file} > /profile/workspace/{out_file} 2>/profile/workspace/{err_file}"
            ),
            vec![json!({ "name": "CLAUDE_CODE_EFFORT_LEVEL", "value": eff })],
        ),
        DriverKind::CodexCli => {
            let codex_eff = if eff == "max" { "high" } else { eff };
            (
                format!(
                    "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache && cd /profile/workspace; \
                     codex exec {model_flag_codex}{cli_arguments} -c model_reasoning_effort=\"{codex_eff}\" - < /profile/workspace/{prompt_file} > /profile/workspace/{out_file} 2>/profile/workspace/{err_file}"
                ),
                Vec::new(),
            )
        }
        _ => {
            let _ = profile_fs::remove(&local_prompt);
            return Err((Error::DriverUnavailable, None));
        }
    };

    if warm::stopping() {
        let _ = profile_fs::remove(&local_prompt);
        return Err((Error::ServiceStopping, None));
    }
    let warm_script = format!("{}{script}", job_exports(&extra_env));
    let warm_job = warm::Job::submit(profile_id, workspace_dir, short, &warm_script);
    if warm_job.is_none() {
        let launch = spawn_profile_pod(&pod_name, org_id, profile_id, &script, extra_env);
        if let Err(err) = launch {
            let _ = profile_fs::remove(&local_prompt);
            return Err((
                err,
                Some("Ni bilo mogoče zagnati izoliranega k3s CLI poda.".to_owned()),
            ));
        }
    }
    emit(
        Level::Info,
        "cli_task_sandbox",
        json!({ "profile_id": profile_id, "warm": warm_job.is_some() }),
    );
    let status = || match &warm_job {
        Some(job) => job.phase(),
        None => awaited_pod_status(&pod_name),
    };

    let mut last_progress = LiveCliProgress {
        phase: if warm_job.is_some() {
            "Agent razmišlja..."
        } else {
            "Zaganjam izoliran k3s pod..."
        }
        .to_owned(),
        ..Default::default()
    };
    on_progress(&last_progress);

    let ended = wait_for_end(Duration::from_secs(180), warm::stopping, || {
        let (phase_now, _) = status();
        if kind == DriverKind::ClaudeCli
            && let Ok(bytes) = read_bounded_output(&local_out, MAX_STREAM_BYTES)
            && !bytes.is_empty()
        {
            let partial = String::from_utf8_lossy(&bytes);
            let (mut live, _, _) = parse_claude_stream_output(&partial);
            if live.phase.is_empty() {
                live.phase = "Claude razmišlja...".to_owned();
            }
            if live != last_progress {
                on_progress(&live);
                last_progress = live;
            }
        } else if phase_now.as_deref() == Some("Running")
            && last_progress.phase == "Zaganjam izoliran k3s pod..."
        {
            last_progress.phase = "Agent razmišlja...".to_owned();
            on_progress(&last_progress);
        }
        phase_now
    });
    let (last_phase_opt, pod_reason) = status();
    let last_phase = last_phase_opt.unwrap_or_else(|| "Unknown".to_owned());
    match &warm_job {
        Some(job) => job.finish(),
        None => delete_pod(&pod_name),
    }

    let output = read_bounded_output(
        &local_out,
        if kind == DriverKind::ClaudeCli {
            MAX_STREAM_BYTES
        } else {
            MAX_OUTPUT_BYTES
        },
    );
    let raw_out = output
        .as_ref()
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .unwrap_or_default();
    let err_preview = read_bounded_output(&local_err, MAX_OUTPUT_BYTES)
        .map(|bytes| redact_error_preview(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    let _ = profile_fs::remove(&local_prompt);
    let _ = profile_fs::remove(&local_out);
    let _ = profile_fs::remove(&local_err);

    // Interrupted by this server, not failed: the daemon leaves the task to be run again.
    let succeeded = ended.map_err(|error| (error, None))?;

    // A truncated JSON transcript or plain-text answer must never be reported as success.
    output.map_err(|error| (error, None))?;

    if kind == DriverKind::ClaudeCli {
        let (final_prog, parsed_resp, stream_err) = parse_claude_stream_output(&raw_out);
        if final_prog != last_progress
            && (!final_prog.thinking.is_empty()
                || !final_prog.tools.is_empty()
                || !final_prog.files.is_empty())
        {
            on_progress(&final_prog);
        }
        if let Some(resp) = parsed_resp
            && succeeded
            && resp.answer.len() <= MAX_OUTPUT_BYTES
        {
            return Ok(resp);
        }
        if let Some(serr) = stream_err {
            eprintln!(
                "{} botbook k3s_cli_sandbox claude stream error: phase={last_phase} err={serr}",
                utc_stamp()
            );
            if limits::is_auth_failure(&serr) {
                return Err(login_expired());
            }
            return Err((Error::DriverUnavailable, Some(format!("Claude: {serr}"))));
        }
    }

    if !succeeded || raw_out.is_empty() {
        eprintln!(
            "{} botbook k3s_cli_sandbox task failed: kind={kind:?} phase={last_phase} reason={pod_reason:?} succeeded={succeeded} out_len={} err={err_preview}",
            utc_stamp(),
            raw_out.len()
        );
        if limits::is_auth_failure(&err_preview) || limits::is_auth_failure(&raw_out) {
            return Err(login_expired());
        }
        let hint = if !err_preview.is_empty() {
            format!("CLI napaka ({last_phase}): {err_preview}")
        } else if let Some(reason) = pod_reason {
            format!("CLI pod ni uspel ({last_phase}): {reason}")
        } else if !succeeded {
            format!("CLI pod ni uspel (faza: {last_phase}).")
        } else {
            "CLI pod je vrnil prazen odgovor.".to_owned()
        };
        return Err((Error::DriverUnavailable, Some(hint)));
    }
    Ok(DriverResponse::unmeasured(raw_out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_for_a_sandbox_ends_on_its_result_or_when_the_server_stops() {
        let long = Duration::from_secs(180);
        let phase = |name: &'static str| move || Some(name.to_owned());
        assert!(matches!(
            wait_for_end(long, || false, phase("Succeeded")),
            Ok(true)
        ));
        assert!(matches!(
            wait_for_end(long, || false, phase("Failed")),
            Ok(false)
        ));
        // A finished answer is kept; a sandbox removed by the shutdown is not a failure.
        assert!(matches!(
            wait_for_end(long, || true, phase("Succeeded")),
            Ok(true)
        ));
        for last in ["Running", "Failed"] {
            let ended = wait_for_end(long, || true, phase(last));
            assert!(matches!(ended, Err(Error::ServiceStopping)));
        }
    }

    #[test]
    fn only_provider_sign_in_pages_are_offered_to_the_user() {
        let log = "Opening browser to sign in\u{2026}\nIf the browser didn't open, visit: https://claude.com/cai/oauth/authorize?code=true&client_id=x\nPaste code here if prompted > ";
        let url = extract_https_url(log).unwrap();
        assert!(is_claude_sign_in_url(&url));
        assert!(!is_claude_sign_in_url("https://claude.com.example.net/"));
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join(".botbook_login_a.log");
        assert!(submit_claude_login_code(&log_path, &Secret::new("bad code".into())).is_err());
        submit_claude_login_code(&log_path, &Secret::new("abcdEFGH#state123".into())).unwrap();
        let code_path = dir.path().join(".botbook_login_a.code");
        assert_eq!(
            fs::read_to_string(&code_path).unwrap(),
            "abcdEFGH#state123\n"
        );
        assert_ne!(login_names().1, login_names().1);
        fs::write(
            &log_path,
            "Paste code here > Login failed: status 400 https://claude.com/x?code=secret\n",
        )
        .unwrap();
        assert_eq!(
            login_failure(&log_path).as_deref(),
            Some("Login failed: status 400")
        );
        discard_login(None, Some(&log_path));
        assert!(!log_path.exists() && !code_path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn only_a_successful_sign_in_drops_the_pasted_token() {
        use std::os::unix::fs::PermissionsExt;
        for succeeds in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().to_str().unwrap();
            let (config, workspace) = (dir.path().join("config"), dir.path().join("workspace"));
            fs::create_dir_all(&config).unwrap();
            fs::create_dir_all(&workspace).unwrap();
            fs::write(config.join(".claude_token"), "sk-ant-oat01-fixture").unwrap();
            fs::write(workspace.join("login.code"), "abcdEFGH#state123\n").unwrap();
            let fake = dir.path().join("claude");
            let body = if succeeds {
                format!("read code && echo \"$code\" > '{root}/config/.credentials.json'")
            } else {
                "exit 1".to_owned()
            };
            fs::write(&fake, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
            let status = std::process::Command::new("sh")
                .arg("-c")
                .arg(claude_login_script("login.log").replace("/profile", root))
                .env("PATH", format!("{root}:/usr/bin:/bin"))
                .status()
                .unwrap();
            assert_eq!(status.success(), succeeds);
            assert_eq!(config.join(".claude_token").exists(), !succeeds);
        }
    }

    #[cfg(unix)]
    #[test]
    fn links_and_pipes_planted_in_a_profile_folder_are_never_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let (config, workspace) = (dir.path().join("config"), dir.path().join("workspace"));
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&workspace).unwrap();
        let outside = dir.path().join("outside");
        fs::write(&outside, "Login failed: server secret").unwrap();
        for planted in [
            workspace.join("answer"),
            workspace.join("login.log"),
            workspace.join("login.code"),
            config.join(".claude_token"),
        ] {
            symlink(&outside, planted).unwrap();
        }
        assert!(read_bounded_output(&workspace.join("answer"), 1024).is_err());
        assert!(login_failure(&workspace.join("login.log")).is_none());
        let code = Secret::new("abcdEFGH#state123".into());
        assert!(submit_claude_login_code(&workspace.join("login.log"), &code).is_err());
        let token = Secret::new("sk-ant-oat01-example-valid-token-value-123456".into());
        assert!(save_claude_token(&config, &token).is_err());
        assert!(matches!(
            ensure_subscription_credentials(DriverKind::ClaudeCli, &config),
            Err(Error::Forbidden)
        ));
        // A whole folder replaced by a link leads nowhere either.
        let elsewhere = dir.path().join("elsewhere");
        symlink(dir.path(), &elsewhere).unwrap();
        assert!(read_bounded_output(&elsewhere.join("outside"), 1024).is_err());
        assert!(save_claude_token(&elsewhere, &token).is_err());
        assert!(!dir.path().join(".claude_token").exists());
        nix::unistd::mkfifo(&workspace.join("pipe"), nix::sys::stat::Mode::S_IRWXU).unwrap();
        assert!(read_bounded_output(&workspace.join("pipe"), 1024).is_err());
        assert_eq!(
            fs::read_to_string(&outside).unwrap(),
            "Login failed: server secret"
        );
    }

    #[test]
    fn pod_names_come_from_the_cluster_list() {
        let list = json!({ "items": [ { "metadata": { "name": "botbook-login-a" } }, {} ] });
        assert_eq!(pod_names(&list), ["botbook-login-a"]);
        assert!(pod_names(&json!({})).is_empty());
    }

    #[test]
    fn claude_cache_tokens_count_inside_the_input_total() {
        let usage = parse_usage_obj(&json!({
            "input_tokens": 3,
            "cache_creation_input_tokens": 500,
            "cache_read_input_tokens": 14000,
            "output_tokens": 7
        }));
        assert_eq!(
            (usage.input, usage.cached_input, usage.output),
            (14503, 14000, 7)
        );
        let huge = parse_usage_obj(&json!({"cache_read_input_tokens": u64::MAX}));
        assert!(huge.cached_input <= huge.input && huge.input <= i64::MAX as u64);
    }

    #[test]
    fn partial_messages_show_the_answer_while_it_is_written() {
        let lines = [
            r#"{"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"Weighing it"}}}"#,
            r#"{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"Hel"}}}"#,
            r#"{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"lo"}}}"#,
        ];
        let (live, done, _) = parse_claude_stream_output(&lines.join("\n"));
        assert_eq!(
            (live.answer.as_str(), live.thinking.as_str()),
            ("Hello", "Weighing it")
        );
        assert_eq!(live.steps, ["Razmišljam...", "Pišem odgovor..."]);
        assert!(done.is_none(), "a partial answer is never a result");
        let complete =
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hello"}]}}"#;
        let (live, _, _) = parse_claude_stream_output(&format!("{}\n{complete}", lines.join("\n")));
        assert_eq!(
            live.answer, "Hello",
            "the complete block replaces the partial one"
        );
    }

    #[test]
    fn pages_are_not_read_without_a_confirmed_egress_rule() {
        assert_eq!(pod_web_access(WebAccess::Full, || false), WebAccess::Search);
        assert_eq!(pod_web_access(WebAccess::Full, || true), WebAccess::Full);
        assert_eq!(pod_web_access(WebAccess::Off, || false), WebAccess::Off);
    }

    #[test]
    fn pod_transport_retains_native_cli_tool_and_config_restrictions() {
        let claude = pod_cli_arguments(DriverKind::ClaudeCli, WebAccess::Off).unwrap();
        for required in [
            "'--tools' ''",
            "'--permission-mode' 'dontAsk'",
            "'--strict-mcp-config'",
            r#"'--mcp-config' '{"mcpServers":{}}'"#,
            "'--setting-sources' ''",
            "'--output-format' 'stream-json'",
            "'--include-partial-messages'",
        ] {
            assert!(claude.contains(required), "missing {required}");
        }
        let codex = pod_cli_arguments(DriverKind::CodexCli, WebAccess::Off).unwrap();
        assert!(codex.contains("'web_search=\"disabled\"'"));
        let with_web = pod_cli_arguments(DriverKind::ClaudeCli, WebAccess::Full).unwrap();
        assert!(with_web.contains("'--tools' 'WebSearch,WebFetch'"));
        assert!(with_web.contains("'--allowedTools' 'WebSearch,WebFetch'"));
        for required in [
            "'--sandbox' 'read-only'",
            "'--ignore-user-config'",
            "'--ignore-rules'",
            "'--strict-config'",
            "'forced_login_method=\"chatgpt\"'",
            "'features.shell_tool=false'",
            "'features.unified_exec=false'",
            "'mcp_servers={}'",
        ] {
            assert!(codex.contains(required), "missing {required}");
        }
        assert!(!codex.contains("'--json'"));
        assert!(!claude.contains("dangerously-skip"));
    }

    #[test]
    fn subscription_cli_keys_cannot_authorize_silent_api_billing() {
        let dir = tempfile::tempdir().unwrap();
        for (kind, filename, key) in [
            (DriverKind::CodexCli, ".openai_api_key", "sk-fixture-openai"),
            (
                DriverKind::AntigravityCli,
                ".google_api_key",
                "AIza-fixture-google",
            ),
            (DriverKind::ClaudeCli, ".claude_token", "sk-ant-api-fixture"),
        ] {
            let path = dir.path().join(filename);
            fs::write(&path, key).unwrap();
            assert!(matches!(
                ensure_subscription_credentials(kind, dir.path()),
                Err(Error::Forbidden)
            ));
            assert_eq!(fs::read_to_string(&path).unwrap(), key);
            fs::remove_file(path).unwrap();
        }
        fs::write(
            dir.path().join(".claude_token"),
            "sk-ant-oat01-fixture-oauth",
        )
        .unwrap();
        assert!(ensure_subscription_credentials(DriverKind::ClaudeCli, dir.path()).is_ok());
        assert!(ensure_subscription_credentials(DriverKind::CodexCli, dir.path()).is_ok());
    }

    #[test]
    fn provider_output_file_reads_reject_overflow_without_truncating_answers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("output");
        fs::write(&path, vec![b'a'; MAX_OUTPUT_BYTES]).unwrap();
        assert_eq!(
            read_bounded_output(&path, MAX_OUTPUT_BYTES).unwrap().len(),
            MAX_OUTPUT_BYTES
        );
        fs::write(&path, vec![b'a'; MAX_OUTPUT_BYTES + 1]).unwrap();
        assert!(matches!(
            read_bounded_output(&path, MAX_OUTPUT_BYTES),
            Err(Error::DriverUnavailable)
        ));
        assert!(read_bounded_output(&dir.path().join("missing"), MAX_OUTPUT_BYTES).is_err());
    }

    #[test]
    fn parses_claude_json_output_with_real_token_usage() {
        let sample = r#"{"type":"result","result":"Pozdrav iz Claude!","usage":{"input_tokens":120,"cache_read_input_tokens":450,"cache_creation_input_tokens":30,"output_tokens":64}}"#;
        let parsed = parse_claude_json_output(sample).unwrap();
        assert_eq!(parsed.answer, "Pozdrav iz Claude!");
        let u = parsed.usage.unwrap();
        assert_eq!(u.input, 600);
        assert_eq!(u.cached_input, 450);
        assert_eq!(u.output, 64);
    }

    #[test]
    fn parses_claude_stream_json_thinking_tools_files_and_result() {
        let stream = concat!(
            r#"{"type":"system","subtype":"init"}"#,
            "\n",
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Checking README.md first."},{"type":"tool_use","name":"Read","input":{"file_path":"/profile/workspace/README.md"}}]}}"#,
            "\n",
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"/profile/workspace/src/main.rs"}}]}}"#,
            "\n",
            r#"{"type":"result","is_error":false,"result":"Končano!","usage":{"input_tokens":50,"cache_read_input_tokens":10,"output_tokens":25}}"#,
            "\n"
        );
        let (prog, resp, err) = parse_claude_stream_output(stream);
        assert!(err.is_none());
        assert_eq!(prog.thinking, "Checking README.md first.");
        assert_eq!(prog.tools, vec!["Read", "Edit"]);
        assert_eq!(
            prog.files,
            vec![
                "/profile/workspace/README.md",
                "/profile/workspace/src/main.rs"
            ]
        );
        let resp = resp.unwrap();
        assert_eq!(resp.answer, "Končano!");
        let u = resp.usage.unwrap();
        assert_eq!(u.input, 60);
        assert_eq!(u.cached_input, 10);
        assert_eq!(u.output, 25);
    }

    #[test]
    fn parses_claude_stream_json_error_and_redacts_secrets() {
        let stream = r#"{"type":"result","is_error":true,"result":"Authentication failed for sk-ant-oat01-secret-token-value"}"#;
        let (_prog, resp, err) = parse_claude_stream_output(stream);
        assert!(resp.is_none());
        let err = err.unwrap();
        assert!(err.contains("Authentication failed"));
        assert!(!err.contains("sk-ant-oat01"));
    }

    #[test]
    fn extracts_codex_device_url_and_code_from_ansi_output() {
        let sample =
            "\x1b[32mOpen https://auth.openai.com/codex/device and enter code ABCD-1234\x1b[0m\n";
        let clean = strip_ansi(sample);
        assert_eq!(
            extract_https_url(&clean),
            Some("https://auth.openai.com/codex/device".into())
        );
        assert_eq!(extract_device_code(&clean), Some("ABCD-1234".into()));
    }

    #[test]
    fn saves_claude_oauth_token_strictly_with_valid_prefix() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save_claude_token(dir.path(), &Secret::new("invalid-short".into())).is_err());
        save_claude_token(
            dir.path(),
            &Secret::new("sk-ant-oat01-example-valid-token-value-123456".into()),
        )
        .unwrap();
        assert!(has_saved_credentials(
            DriverKind::ClaudeCli,
            dir.path(),
            dir.path()
        ));
    }

    #[test]
    fn safe_model_arg_accepts_valid_models_and_rejects_injection() {
        assert_eq!(
            safe_model_arg(Some("claude-sonnet-4-6")),
            Some("claude-sonnet-4-6")
        );
        assert_eq!(safe_model_arg(Some("gpt-5.3-codex")), Some("gpt-5.3-codex"));
        assert_eq!(safe_model_arg(Some("  ")), None);
        assert_eq!(safe_model_arg(Some("claude; rm -rf /")), None);
        assert_eq!(safe_model_arg(Some("\"$(id)\"")), None);
    }

    #[test]
    fn billed_api_keys_are_refused_and_never_count_as_signed_in() {
        let dir = tempfile::tempdir().unwrap();
        let key = Secret::new("sk-ant-api03-example-billed-key-value-123456".into());
        assert!(save_claude_token(dir.path(), &key).is_err());
        assert!(!dir.path().join(".claude_token").exists());
        let signed_in = |kind| has_saved_credentials(kind, dir.path(), dir.path());
        fs::write(dir.path().join("auth.json"), "{}").unwrap();
        assert!(signed_in(DriverKind::CodexCli));
        // Left by an earlier version: tasks are refused, so the profile asks for a sign-in.
        fs::write(dir.path().join(".openai_api_key"), "sk-proj-old").unwrap();
        assert!(!signed_in(DriverKind::CodexCli));
        fs::write(dir.path().join(".google_api_key"), "AIza-old").unwrap();
        assert!(!signed_in(DriverKind::AntigravityCli));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_successful_codex_sign_in_drops_an_old_api_key() {
        use std::os::unix::fs::PermissionsExt;
        for succeeds in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().to_str().unwrap();
            let key = dir.path().join("config/.openai_api_key");
            fs::create_dir_all(dir.path().join("config")).unwrap();
            fs::create_dir_all(dir.path().join("workspace")).unwrap();
            fs::write(&key, "sk-proj-old").unwrap();
            let fake = dir.path().join("codex");
            fs::write(&fake, format!("#!/bin/sh\nexit {}\n", i32::from(!succeeds))).unwrap();
            fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
            let status = std::process::Command::new("sh")
                .arg("-c")
                .arg(codex_login_script("login.log").replace("/profile", root))
                .env("PATH", format!("{root}:/usr/bin:/bin"))
                .status()
                .unwrap();
            assert_eq!(status.success(), succeeds);
            assert_eq!(key.exists(), !succeeds);
        }
    }
}
