//! Per-agent reasoning effort level (`low` | `medium` | `high` | `max`) and optional model override,
//! persisted under DATA_DIR.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::{Error, Uuid};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path as FsPath, PathBuf},
};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetAgentEffortRequest {
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct AgentActivitySnapshot {
    pub task_id: Option<Uuid>,
    pub state: String,
    pub phase: String,
    pub started_at_ms: u64,
    pub finished_at_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub thinking: Option<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
    pub error_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentEffortsView {
    pub efforts: HashMap<Uuid, String>,
    pub models: HashMap<Uuid, String>,
    pub activity: HashMap<Uuid, AgentActivitySnapshot>,
}

fn setting_path(root: &FsPath, org: Uuid, filename: &str) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join(filename)
}

fn load_map(root: &FsPath, org: Uuid, filename: &str) -> Result<HashMap<Uuid, String>, Error> {
    let path = setting_path(root, org, filename);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(_) => Err(Error::Storage),
    }
}

fn save_map(
    root: &FsPath,
    org: Uuid,
    filename: &str,
    map: &HashMap<Uuid, String>,
) -> Result<(), Error> {
    let path = setting_path(root, org, filename);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| Error::Storage)?;
    }
    let bytes = serde_json::to_vec_pretty(map).map_err(|_| Error::Storage)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| Error::Storage)?;
    std::fs::rename(&tmp, &path).map_err(|_| Error::Storage)?;
    Ok(())
}

fn normalize_effort(raw: &str) -> Result<String, Error> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "low" => Ok("low".to_owned()),
        "medium" => Ok("medium".to_owned()),
        "high" => Ok("high".to_owned()),
        "max" => Ok("max".to_owned()),
        _ => Err(Error::InvalidInput),
    }
}

fn normalize_model(raw: &str) -> Result<Option<String>, Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 120
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'))
    {
        return Err(Error::InvalidInput);
    }
    Ok(Some(trimmed.to_owned()))
}

fn load_activity_map(root: &FsPath, org: Uuid) -> HashMap<Uuid, AgentActivitySnapshot> {
    let path = setting_path(root, org, "agent_activity.json");
    std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/efforts",params(("org"=Uuid,Path)),responses((status=200,body=AgentEffortsView),(status=401)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<AgentEffortsView>, ApiError> {
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    let (efforts, models, activity) = tokio::task::spawn_blocking(move || -> Result<_, Error> {
        let efforts = load_map(&root, org, "agent_effort.json")?;
        let models = load_map(&root, org, "agent_models.json")?;
        let activity = load_activity_map(&root, org);
        Ok((efforts, models, activity))
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(Json(AgentEffortsView {
        efforts,
        models,
        activity,
    }))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/effort",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetAgentEffortRequest,responses((status=204),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn set(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetAgentEffortRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    if body.effort.is_none() && body.model.is_none() {
        return Err(Error::InvalidInput.into());
    }
    let effort_update = match body.effort.as_deref() {
        Some(raw) => Some(normalize_effort(raw)?),
        None => None,
    };
    let model_update = match body.model.as_deref() {
        Some(raw) => Some(normalize_model(raw)?),
        None => None,
    };
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<(), Error> {
        if let Some(normalized) = effort_update {
            let mut efforts = load_map(&root, org, "agent_effort.json")?;
            efforts.insert(agent, normalized);
            save_map(&root, org, "agent_effort.json", &efforts)?;
        }
        if let Some(model_opt) = model_update {
            let mut models = load_map(&root, org, "agent_models.json")?;
            match model_opt {
                Some(m) => {
                    models.insert(agent, m);
                }
                None => {
                    models.remove(&agent);
                }
            }
            save_map(&root, org, "agent_models.json", &models)?;
        }
        Ok(())
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/agents/efforts", get(list))
        .route("/v1/orgs/{org}/agents/{agent}/effort", put(set))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_validation_rejects_shell_metacharacters() {
        assert_eq!(
            normalize_model("claude-opus-4-6").unwrap().as_deref(),
            Some("claude-opus-4-6")
        );
        assert_eq!(
            normalize_model("hf.co/unsloth/Qwen3.6-35B-A3B-GGUF:UD-Q4_K_XL")
                .unwrap()
                .as_deref(),
            Some("hf.co/unsloth/Qwen3.6-35B-A3B-GGUF:UD-Q4_K_XL")
        );
        assert_eq!(normalize_model("   ").unwrap(), None);
        assert!(normalize_model("claude; rm -rf /").is_err());
        assert!(normalize_model("$(whoami)").is_err());
        assert!(normalize_model("model with spaces").is_err());
    }

    #[test]
    fn effort_and_model_maps_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let org = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let mut models = HashMap::new();
        models.insert(agent, "claude-sonnet-4-6".to_owned());
        save_map(dir.path(), org, "agent_models.json", &models).unwrap();
        let loaded = load_map(dir.path(), org, "agent_models.json").unwrap();
        assert_eq!(
            loaded.get(&agent).map(String::as_str),
            Some("claude-sonnet-4-6")
        );
    }
}
