//! Explicit owner configuration for text-only OpenAI-compatible endpoints.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::HeaderMap,
    routing::get,
};
use botbook_core::{
    Error, Secret, Uuid,
    endpoint::{EndpointSource, EndpointView, LOCAL_MODEL_PRESETS, LocalModelPreset},
};
use botbook_store::endpoints::EndpointUpdate;
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ConfigureEndpoint {
    origin: String,
    model: String,
    source: EndpointSource,
    #[serde(default)]
    #[schema(value_type=Option<String>,format=Password,write_only)]
    api_key: Option<Secret>,
    #[serde(default)]
    api_key_opt_in: bool,
    #[serde(default)]
    enabled: bool,
    expected_revision: u64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/endpoint",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=200,body=EndpointView),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn endpoint(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<EndpointView>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.endpoint(&actor, profile)?.ok_or(Error::NotFound)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/profiles/{profile}/endpoint",params(("org"=Uuid,Path),("profile"=Uuid,Path)),request_body=ConfigureEndpoint,responses((status=200,body=EndpointView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn configure(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<ConfigureEndpoint>, JsonRejection>,
) -> Result<Json<EndpointView>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_endpoint(
                &actor,
                profile,
                &EndpointUpdate {
                    origin: body.origin,
                    model: body.model,
                    source: body.source,
                    api_key: body.api_key,
                    api_key_opt_in: body.api_key_opt_in,
                    enabled: body.enabled,
                    expected_revision: body.expected_revision,
                },
            )
        })
        .await?,
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/models/presets",params(("org"=Uuid,Path)),responses((status=200,body=Vec<LocalModelPreset>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn presets(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<&'static [LocalModelPreset]>, ApiError> {
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    Ok(Json(LOCAL_MODEL_PRESETS))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/models/presets", get(presets))
        .route(
            "/v1/orgs/{org}/profiles/{profile}/endpoint",
            get(endpoint).put(configure),
        )
}
