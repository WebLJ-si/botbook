//! Per-agent proactivity: administrators only.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::HeaderMap,
    routing::{get, put},
};
use botbook_core::{AgentProactivity, Error, SetAgentProactivity, Uuid};

#[utoipa::path(get,path="/v1/orgs/{org}/agents/proactivity",params(("org"=Uuid,Path)),responses((status=200,body=Vec<AgentProactivity>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<AgentProactivity>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.agent_proactivity(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/proactivity",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetAgentProactivity,responses((status=200,body=AgentProactivity),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetAgentProactivity>, JsonRejection>,
) -> Result<Json<AgentProactivity>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_agent_proactivity(&actor, agent, &body)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/agents/proactivity", get(list))
        .route("/v1/orgs/{org}/agents/{agent}/proactivity", put(set))
}
