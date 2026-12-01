//! One agent's conversations as a downloadable file.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, header},
    response::IntoResponse,
    routing::get,
};
use botbook_core::Uuid;

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/history",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,description="Markdown history; own conversations only unless administrator"),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn agent(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let text = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.agent_history_markdown(&actor, agent)
    })
    .await?;
    Ok((
        [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
        text,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route("/v1/orgs/{org}/agents/{agent}/history", get(agent))
}
