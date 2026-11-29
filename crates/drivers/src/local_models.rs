//! Opt-in, loopback-only local model lifecycle manager (install, start, stop/unload on demand).
//! Off by default unless `BOTBOOK_LOCAL_MODEL_ORIGIN` is explicitly set to a canonical loopback origin.
use botbook_core::{
    Error, Result,
    endpoint::{
        EndpointSource, LOCAL_MODEL_PRESETS, LocalModelItemStatus, LocalModelPreset,
        LocalModelsStatus, validate_endpoint,
    },
};
use serde::Deserialize;
use std::time::Duration;

const ENV_ORIGIN: &str = "BOTBOOK_LOCAL_MODEL_ORIGIN";
const DEFAULT_KEEP_ALIVE: &str = "5m";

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
    let raw = std::env::var(ENV_ORIGIN).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    validate_endpoint(trimmed, "probe", EndpointSource::Local, None, false, true).ok()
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
