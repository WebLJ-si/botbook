//! Per-agent reasoning effort level (`low` | `medium` | `high` | `max`), persisted under DATA_DIR.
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
    pub effort: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentEffortsView {
    pub efforts: HashMap<Uuid, String>,
}

fn effort_path(root: &FsPath, org: Uuid) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join("agent_effort.json")
}

fn load_efforts(root: &FsPath, org: Uuid) -> Result<HashMap<Uuid, String>, Error> {
    let path = effort_path(root, org);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(_) => Err(Error::Storage),
    }
}

fn save_efforts(root: &FsPath, org: Uuid, efforts: &HashMap<Uuid, String>) -> Result<(), Error> {
    let path = effort_path(root, org);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| Error::Storage)?;
    }
    let bytes = serde_json::to_vec_pretty(efforts).map_err(|_| Error::Storage)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| Error::Storage)?;
    std::fs::rename(&tmp, &path).map_err(|_| Error::Storage)?;
    Ok(())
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
    let efforts = tokio::task::spawn_blocking(move || load_efforts(&root, org))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(Json(AgentEffortsView { efforts }))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/effort",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetAgentEffortRequest,responses((status=204),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn set(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetAgentEffortRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let normalized = match body.effort.trim().to_ascii_lowercase().as_str() {
        "low" => "low",
        "medium" => "medium",
        "high" => "high",
        "max" => "max",
        _ => return Err(Error::InvalidInput.into()),
    }
    .to_owned();
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let mut efforts = load_efforts(&root, org)?;
        efforts.insert(agent, normalized);
        save_efforts(&root, org, &efforts)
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
