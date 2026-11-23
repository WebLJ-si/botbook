use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{Agent, DriverKind, Error, Profile, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct ProfileView {
    profile: Profile,
    execution_available: Option<bool>,
    unavailable_reason: Option<String>,
}
fn view(profile: Profile) -> ProfileView {
    let available = profile.kind == DriverKind::Mock;
    ProfileView {
        profile,
        execution_available: available.then_some(true),
        unavailable_reason: if available {
            None
        } else {
            Some("runtime_check_required".into())
        },
    }
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProfile {
    name: String,
    kind: DriverKind,
    #[serde(default)]
    subscription_opt_in: bool,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAgent {
    name: String,
    profile_id: Uuid,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Rebind {
    profile_id: Uuid,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    subscription_opt_in: bool,
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/consent",params(("org"=Uuid,Path),("profile"=Uuid,Path)),request_body=Consent,responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn consent(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Consent>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_profile_consent(&actor, profile, body.subscription_opt_in)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/profiles",params(("org"=Uuid,Path)),responses((status=200,body=Vec<ProfileView>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn profiles(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<ProfileView>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.profiles(&actor)
        })
        .await?
        .into_iter()
        .map(view)
        .collect(),
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles",params(("org"=Uuid,Path)),request_body=CreateProfile,responses((status=201,body=ProfileView),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_profile(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateProfile>, JsonRejection>,
) -> Result<(StatusCode, Json<ProfileView>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let profile = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_profile(&actor, &body.name, body.kind, body.subscription_opt_in)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(view(profile))))
}
#[utoipa::path(get,path="/v1/orgs/{org}/agents",params(("org"=Uuid,Path)),responses((status=200,body=Vec<Agent>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn agents(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<Agent>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.agents(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/agents",params(("org"=Uuid,Path)),request_body=CreateAgent,responses((status=201,body=Agent),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_agent(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateAgent>, JsonRejection>,
) -> Result<(StatusCode, Json<Agent>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let agent = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_agent(&actor, &body.name, body.profile_id)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(agent)))
}
#[utoipa::path(post,path="/v1/orgs/{org}/agents/{agent}/profile",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=Rebind,responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn rebind(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Rebind>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.rebind_agent(&actor, agent, body.profile_id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/profiles",
            get(profiles).post(create_profile),
        )
        .route("/v1/orgs/{org}/agents", get(agents).post(create_agent))
        .route("/v1/orgs/{org}/profiles/{profile}/consent", post(consent))
        .route("/v1/orgs/{org}/agents/{agent}/profile", post(rebind))
}
