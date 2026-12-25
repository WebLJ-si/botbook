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
use botbook_store::ui_documents::{AgentSettings, UiDocument};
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
    /// Replaces the agent's model choices for its backup profiles; an empty name means default.
    #[serde(default)]
    pub backup_models: Option<HashMap<Uuid, String>>,
    /// Web search and page reading for this agent; on unless turned off.
    #[serde(default)]
    pub web: Option<bool>,
    /// Page reading; unset, it is on only for an agent without a vault.
    #[serde(default)]
    pub web_fetch: Option<bool>,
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
    /// The answer written so far.
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub steps: Vec<String>,
}

impl AgentActivitySnapshot {
    fn hide_content(&mut self) {
        self.phase.clear();
        self.thinking = None;
        self.answer = None;
        self.error_hint = None;
        self.tools.clear();
        self.files.clear();
        self.steps.clear();
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentEffortsView {
    pub efforts: HashMap<Uuid, String>,
    pub models: HashMap<Uuid, String>,
    pub backup_models: HashMap<Uuid, HashMap<Uuid, String>>,
    pub activity: HashMap<Uuid, AgentActivitySnapshot>,
    pub web_off: Vec<Uuid>,
    /// Agents which may open web pages now.
    pub web_fetch_on: Vec<Uuid>,
}

fn setting_path(root: &FsPath, org: Uuid, filename: &str) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join(filename)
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
    let (settings, activity, web_fetch_on) =
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            let settings = db.ui_document::<AgentSettings>(&actor, UiDocument::AgentSettings)?;
            let mut activity = load_activity_map(&root, org);
            // What a model reads and writes belongs to whoever may read the task.
            for snapshot in activity.values_mut() {
                let visible = actor.admin().is_ok()
                    || snapshot
                        .task_id
                        .is_some_and(|task| db.task(&actor, task).is_ok());
                if !visible {
                    snapshot.hide_content();
                }
            }
            Ok((settings, activity, db.web_fetch_agents(&actor)?))
        })
        .await?;
    let AgentSettings {
        efforts,
        models,
        backup_models,
        web_off,
        ..
    } = settings;
    Ok(Json(AgentEffortsView {
        efforts,
        models,
        backup_models,
        activity,
        web_off: web_off.into_iter().collect(),
        web_fetch_on,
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
    if body.effort.is_none()
        && body.model.is_none()
        && body.backup_models.is_none()
        && body.web.is_none()
        && body.web_fetch.is_none()
    {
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
    let backups_update = match body.backup_models {
        Some(chosen) => {
            // A route holds at most sixteen links.
            if chosen.len() > 16 {
                return Err(Error::InvalidInput.into());
            }
            let mut normalized = HashMap::new();
            for (profile, raw) in chosen {
                if let Some(model) = normalize_model(&raw)? {
                    normalized.insert(profile, model);
                }
            }
            Some(normalized)
        }
        None => None,
    };
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        if !db.agents(&actor)?.iter().any(|a| a.id == agent) {
            return Err(Error::NotFound);
        }
        db.update_ui_document(
            &actor,
            UiDocument::AgentSettings,
            |settings: &mut AgentSettings| {
                if let Some(chosen) = backups_update {
                    if chosen.is_empty() {
                        settings.backup_models.remove(&agent);
                    } else {
                        settings.backup_models.insert(agent, chosen);
                    }
                }
                match body.web {
                    Some(true) => {
                        settings.web_off.remove(&agent);
                    }
                    Some(false) => {
                        settings.web_off.insert(agent);
                    }
                    None => {}
                }
                if let Some(fetch) = body.web_fetch {
                    settings.web_fetch.insert(agent, fetch);
                }
                if let Some(effort) = effort_update {
                    settings.efforts.insert(agent, effort);
                }
                if let Some(model) = model_update {
                    match model {
                        Some(model) => {
                            settings.models.insert(agent, model);
                        }
                        None => {
                            settings.models.remove(&agent);
                        }
                    }
                }
                Ok(())
            },
        )
    })
    .await?;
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
    fn hidden_activity_keeps_only_the_state() {
        let mut snapshot = AgentActivitySnapshot {
            state: "working".into(),
            phase: "Read: secret.txt".into(),
            thinking: Some("private".into()),
            answer: Some("private".into()),
            steps: vec!["Read: secret.txt".into()],
            ..Default::default()
        };
        snapshot.hide_content();
        assert!(
            !serde_json::to_string(&snapshot)
                .unwrap()
                .contains("private")
        );
        assert!(!serde_json::to_string(&snapshot).unwrap().contains("secret"));
        assert_eq!(snapshot.state, "working");
    }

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
}
