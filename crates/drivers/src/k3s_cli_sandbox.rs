//! True Kubernetes (k3s) Per-Profile Pod Sandbox for Claude Code & Codex CLI.
//!
//! Used on Linux hosts without Landlock LSM (such as TrueNAS SCALE Dragonfish) when
//! `BOTBOOK_DESKTOP_RUNNER_ENABLED=1` and running inside k3s. Each login or task spawns an
//! ephemeral Pod mounting ONLY that single profile's directory (`/profile`), providing full
//! mount/PID/container namespace isolation with zero access to `vault.key`, `store.sqlite`,
//! or other profiles. Secrets are never placed in Pod specs or environment literals.
use crate::DriverResponse;
use botbook_core::{DriverKind, Error, Result, Secret, Uuid};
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
    let (http, base, ns, token) = k8s_client().ok_or(Error::DriverUnavailable)?;
    let host_dir = host_profile_dir(org_id, profile_id)?;
    let puid: i64 = std::env::var("PUID")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(568);
    let pgid: i64 = std::env::var("PGID")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(568);

    let mut env = vec![
        json!({ "name": "HOME", "value": "/profile/home" }),
        json!({ "name": "XDG_CONFIG_HOME", "value": "/profile/config" }),
        json!({ "name": "XDG_CACHE_HOME", "value": "/profile/workspace/.cache" }),
        json!({ "name": "CLAUDE_CONFIG_DIR", "value": "/profile/config" }),
        json!({ "name": "CODEX_HOME", "value": "/profile/config" }),
        json!({ "name": "TMPDIR", "value": "/profile/workspace/.tmp" }),
    ];
    env.extend(extra_env);

    let pod = json!({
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
                "workingDir": "/profile/workspace",
                "env": env,
                "securityContext": {
                    "allowPrivilegeEscalation": false
                },
                "resources": {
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
    let resp = http
        .post(format!("{base}/api/v1/namespaces/{ns}/pods"))
        .bearer_auth(&token)
        .json(&pod)
        .send()
        .map_err(|_| Error::DriverUnavailable)?;
    if !resp.status().is_success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

fn pod_phase(pod_name: &str) -> Option<String> {
    let (http, base, ns, token) = k8s_client()?;
    let resp = http
        .get(format!("{base}/api/v1/namespaces/{ns}/pods/{pod_name}"))
        .bearer_auth(&token)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().ok()?;
    val.pointer("/status/phase")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

pub fn delete_pod(pod_name: &str) {
    if let Some((http, base, ns, token)) = k8s_client() {
        let _ = http
            .delete(format!("{base}/api/v1/namespaces/{ns}/pods/{pod_name}"))
            .bearer_auth(&token)
            .send();
    }
}

/// Stores a headless Claude Code OAuth/API token (`claude setup-token` -> `sk-ant-oat01-...`)
/// strictly inside the owning profile's isolated config directory (mode 0600).
pub fn save_claude_token(config_dir: &Path, token: &Secret) -> Result<()> {
    let trimmed = token.expose().trim();
    if trimmed.len() < 16
        || trimmed.len() > 4096
        || !trimmed.bytes().all(|b| b.is_ascii_graphic())
        || !(trimmed.starts_with("sk-ant-oat") || trimmed.starts_with("sk-ant-api"))
    {
        return Err(Error::InvalidInput);
    }
    fs::create_dir_all(config_dir).map_err(|_| Error::Storage)?;
    let path = config_dir.join(".claude_token");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|_| Error::Storage)?;
        f.write_all(trimmed.as_bytes())
            .map_err(|_| Error::Storage)?;
        f.sync_all().map_err(|_| Error::Storage)?;
    }
    #[cfg(not(unix))]
    {
        fs::write(&path, trimmed.as_bytes()).map_err(|_| Error::Storage)?;
    }
    Ok(())
}

pub fn has_saved_credentials(kind: DriverKind, home_dir: &Path, config_dir: &Path) -> bool {
    match kind {
        DriverKind::ClaudeCli => {
            config_dir.join(".claude_token").is_file()
                || config_dir.join(".credentials.json").is_file()
                || home_dir.join(".claude/.credentials.json").is_file()
        }
        DriverKind::CodexCli => {
            config_dir.join("auth.json").is_file() || home_dir.join(".codex/auth.json").is_file()
        }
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
    let log_path = workspace_dir.join(".botbook_login.log");
    let _ = fs::remove_file(&log_path);
    let short = Uuid::new_v4().simple().to_string();
    let pod_name = format!("botbook-login-{}", &short[..10]);
    let script = "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache && codex login --device-auth > /profile/workspace/.botbook_login.log 2>&1";
    spawn_profile_pod(&pod_name, org_id, profile_id, script, Vec::new())?;
    Ok((pod_name, log_path))
}

pub fn poll_codex_device_login(
    pod_name: &str,
    log_path: &Path,
) -> (Option<String>, Option<String>, Option<String>) {
    let text = fs::read_to_string(log_path).unwrap_or_default();
    let stripped = strip_ansi(&text);
    let url = extract_https_url(&stripped);
    let code = extract_device_code(&stripped);
    let phase = pod_phase(pod_name);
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
        if cleaned.starts_with("https://") && cleaned.len() <= 512 {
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
    if !is_available() {
        return Err(Error::SandboxUnavailable);
    }
    fs::create_dir_all(workspace_dir).map_err(|_| Error::Storage)?;
    let run_id = Uuid::new_v4().simple().to_string();
    let short = &run_id[..10];
    let pod_name = format!("botbook-cli-{short}");
    let prompt_file = format!(".botbook_prompt_{short}.txt");
    let out_file = format!(".botbook_out_{short}.txt");
    let err_file = format!(".botbook_err_{short}.txt");

    let local_prompt = workspace_dir.join(&prompt_file);
    let local_out = workspace_dir.join(&out_file);
    let local_err = workspace_dir.join(&err_file);
    fs::write(&local_prompt, prompt.as_bytes()).map_err(|_| Error::Storage)?;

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

    let (script, extra_env) = match kind {
        DriverKind::ClaudeCli => (
            format!(
                "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache; \
                 if [ -f /profile/config/.claude_token ]; then \
                   TOK=\"$(cat /profile/config/.claude_token)\"; \
                   case \"$TOK\" in sk-ant-oat*) export CLAUDE_CODE_OAUTH_TOKEN=\"$TOK\";; *) export ANTHROPIC_API_KEY=\"$TOK\";; esac; \
                 fi; \
                 claude -p {model_flag_claude}--output-format text < /profile/workspace/{prompt_file} > /profile/workspace/{out_file} 2>/profile/workspace/{err_file}"
            ),
            vec![json!({ "name": "CLAUDE_CODE_EFFORT_LEVEL", "value": eff })],
        ),
        DriverKind::CodexCli => {
            let codex_eff = if eff == "max" { "high" } else { eff };
            (
                format!(
                    "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache; \
                     codex exec {model_flag_codex}--skip-git-repo-check -c model_reasoning_effort=\"{codex_eff}\" - < /profile/workspace/{prompt_file} > /profile/workspace/{out_file} 2>/profile/workspace/{err_file}"
                ),
                Vec::new(),
            )
        }
        _ => {
            let _ = fs::remove_file(&local_prompt);
            return Err(Error::DriverUnavailable);
        }
    };

    let launch = spawn_profile_pod(&pod_name, org_id, profile_id, &script, extra_env);
    if let Err(err) = launch {
        let _ = fs::remove_file(&local_prompt);
        return Err(err);
    }

    let deadline = Instant::now() + Duration::from_secs(120);
    let mut succeeded = false;
    while Instant::now() < deadline {
        match pod_phase(&pod_name).as_deref() {
            Some("Succeeded") => {
                succeeded = true;
                break;
            }
            Some("Failed") => break,
            _ => std::thread::sleep(Duration::from_millis(600)),
        }
    }
    delete_pod(&pod_name);

    let answer = fs::read(&local_out)
        .ok()
        .map(|mut b| {
            b.truncate(MAX_OUTPUT_BYTES);
            String::from_utf8_lossy(&b).trim().to_owned()
        })
        .unwrap_or_default();
    let _ = fs::remove_file(&local_prompt);
    let _ = fs::remove_file(&local_out);
    let _ = fs::remove_file(&local_err);

    if !succeeded || answer.is_empty() {
        return Err(Error::DriverUnavailable);
    }
    Ok(DriverResponse::unmeasured(answer))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
