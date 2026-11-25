//! Per-user response suggestions. No role, profile, tool or spending settings are accepted here.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::HeaderMap,
    routing::get,
};
use botbook_core::{Error, Uuid, preferences::*};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdatePreferences {
    preferred_language: AnswerLanguage,
    response_detail: ResponseDetail,
    expected_revision: i64,
}
#[utoipa::path(get,path="/v1/orgs/{org}/preferences",params(("org"=Uuid,Path)),responses((status=200,body=UserPreferences),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn read(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<UserPreferences>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.user_preferences(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(put,path="/v1/orgs/{org}/preferences",params(("org"=Uuid,Path)),request_body=UpdatePreferences,responses((status=200,body=UserPreferences),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn update(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<UpdatePreferences>, JsonRejection>,
) -> Result<Json<UserPreferences>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_user_preferences(
                &actor,
                body.preferred_language,
                body.response_detail,
                body.expected_revision,
            )
        })
        .await?,
    ))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new().route("/v1/orgs/{org}/preferences", get(read).put(update))
}
