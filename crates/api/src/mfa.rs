use super::{ApiError, ApiState, bearer, db, identity::TokenResponse};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use botbook_core::{Error, Principal, Secret, Uuid};
use botbook_store::OrgStore;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasswordProof {
    #[schema(value_type=String,format=Password,write_only)]
    password: Secret,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorProof {
    #[schema(value_type=String,format=Password,write_only)]
    password: Secret,
    #[schema(value_type=String,write_only)]
    code: Secret,
}
#[derive(Serialize, ToSchema)]
pub struct EnrollmentResponse {
    secret: String,
    uri: String,
    expires_at: i64,
}
#[derive(Serialize, ToSchema)]
pub struct ConfirmationResponse {
    authentication: TokenResponse,
    recovery_codes: Vec<String>,
}
async fn reauth<T: Send + 'static>(
    state: ApiState,
    org: Uuid,
    headers: HeaderMap,
    operation: impl FnOnce(&mut OrgStore, Principal) -> botbook_core::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    let slots = state.login_slots.clone();
    // Authenticate before taking a slot, so anonymous calls cannot starve logins.
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        let _permit = slots.try_acquire_owned().map_err(|_| Error::RateLimited)?;
        operation(db, actor)
    })
    .await
}
#[utoipa::path(post,path="/v1/orgs/{org}/auth/totp/enroll",params(("org"=Uuid,Path)),request_body=PasswordProof,responses((status=200,body=EnrollmentResponse),(status=401),(status=409),(status=429)),security(("bearer"=[])))]
pub(super) async fn begin(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<PasswordProof>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let enrollment = reauth(state, org, headers, move |db, actor| {
        db.begin_totp(&actor, &body.password)
    })
    .await?;
    Ok((
        [("cache-control", "no-store")],
        Json(EnrollmentResponse {
            secret: enrollment.secret.expose().to_owned(),
            uri: enrollment.uri.expose().to_owned(),
            expires_at: enrollment.expires_at,
        }),
    )
        .into_response())
}
#[utoipa::path(post,path="/v1/orgs/{org}/auth/totp/confirm",params(("org"=Uuid,Path)),request_body=FactorProof,responses((status=200,body=ConfirmationResponse),(status=401),(status=409),(status=429)),security(("bearer"=[])))]
pub(super) async fn confirm(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<FactorProof>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let result = reauth(state, org, headers, move |db, actor| {
        db.confirm_totp(&actor, &body.password, &body.code)
    })
    .await?;
    let body = ConfirmationResponse {
        authentication: TokenResponse {
            token: result.grant.token.expose().to_owned(),
            info: result.grant.info,
        },
        recovery_codes: result
            .recovery_codes
            .iter()
            .map(|value| value.expose().to_owned())
            .collect(),
    };
    Ok(([("cache-control", "no-store")], Json(body)).into_response())
}
#[utoipa::path(post,path="/v1/orgs/{org}/auth/totp/disable",params(("org"=Uuid,Path)),request_body=FactorProof,responses((status=204),(status=401),(status=409),(status=429)),security(("bearer"=[])))]
pub(super) async fn disable(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<FactorProof>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    reauth(state, org, headers, move |db, actor| {
        db.disable_totp(&actor, &body.password, &body.code)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/auth/totp/enroll", post(begin))
        .route("/v1/orgs/{org}/auth/totp/confirm", post(confirm))
        .route("/v1/orgs/{org}/auth/totp/disable", post(disable))
}
