//! Owner-bound provider onboarding. Only authorization challenges, never CLI transcripts, leave API.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use botbook_core::{DriverKind, Error, Secret, Uuid};
use botbook_drivers::cli_connections::{ConnectionState, ConnectionView};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct Connection {
    id: Uuid,
    profile_id: Uuid,
    provider: DriverKind,
    state: String,
    expires_at: u64,
    auth_url: Option<String>,
    user_code: Option<String>,
    error: Option<String>,
}
impl From<ConnectionView> for Connection {
    fn from(view: ConnectionView) -> Self {
        let state = match view.state {
            ConnectionState::Starting => "starting",
            ConnectionState::Waiting => "waiting",
            ConnectionState::Exchanging => "exchanging",
            ConnectionState::Completed => "completed",
            ConnectionState::Failed => "failed",
            ConnectionState::Cancelled => "cancelled",
            ConnectionState::Expired => "expired",
        };
        Self {
            id: view.id,
            profile_id: view.profile_id,
            provider: view.provider,
            state: state.into(),
            expires_at: view.expires_at,
            auth_url: view.auth_url,
            user_code: view.user_code,
            error: view.error.map(str::to_owned),
        }
    }
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SubmitCode {
    #[schema(value_type=String,format=Password,write_only)]
    code: Secret,
}
fn response(status: StatusCode, view: ConnectionView) -> Response {
    (
        status,
        [("cache-control", "no-store")],
        Json(Connection::from(view)),
    )
        .into_response()
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/connections",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=201,body=Connection),(status=400),(status=401),(status=403),(status=409),(status=503)),security(("bearer"=[])))]
pub(super) async fn start(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let manager = state.connections;
    let runtime = state.runtime;
    let root = state.store.root().to_path_buf();
    let permit = state
        .cli_slots
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        let _permit = permit;
        let metadata = db.owned_profile(&actor, profile)?;
        if !matches!(
            metadata.kind,
            DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli
        ) {
            return Err(Error::InvalidInput);
        }
        let paths = db.owned_profile_paths(&actor, profile)?;
        let runner = runtime.runner(&root, &metadata, paths.home, paths.config, paths.workspace)?;
        db.record_profile_connection(&actor, profile, "profile.connection_requested")?;
        manager.start(org, actor.user_id, profile, runner)
    })
    .await?;
    Ok(response(StatusCode::CREATED, view))
}
#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/connections/{connection}",params(("org"=Uuid,Path),("profile"=Uuid,Path),("connection"=Uuid,Path)),responses((status=200,body=Connection),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn view(
    State(state): State<ApiState>,
    Path((org, profile, connection)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let manager = state.connections;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        manager.view(org, actor.user_id, profile, connection)
    })
    .await?;
    Ok(response(StatusCode::OK, view))
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/connections/{connection}/code",params(("org"=Uuid,Path),("profile"=Uuid,Path),("connection"=Uuid,Path)),request_body=SubmitCode,responses((status=200,body=Connection),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn code(
    State(state): State<ApiState>,
    Path((org, profile, connection)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SubmitCode>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let manager = state.connections;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        // Check exact session scope before recording a requested side effect.
        manager.view(org, actor.user_id, profile, connection)?;
        db.record_profile_connection(&actor, profile, "profile.connection_code_submitted")?;
        manager.submit(org, actor.user_id, profile, connection, &body.code)
    })
    .await?;
    Ok(response(StatusCode::OK, view))
}
#[utoipa::path(delete,path="/v1/orgs/{org}/profiles/{profile}/connections/{connection}",params(("org"=Uuid,Path),("profile"=Uuid,Path),("connection"=Uuid,Path)),responses((status=200,body=Connection),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn cancel(
    State(state): State<ApiState>,
    Path((org, profile, connection)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let manager = state.connections;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        manager.view(org, actor.user_id, profile, connection)?;
        db.record_profile_connection(&actor, profile, "profile.connection_cancel_requested")?;
        manager.cancel(org, actor.user_id, profile, connection)
    })
    .await?;
    Ok(response(StatusCode::OK, view))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/profiles/{profile}/connections", post(start))
        .route(
            "/v1/orgs/{org}/profiles/{profile}/connections/{connection}",
            axum::routing::get(view).delete(cancel),
        )
        .route(
            "/v1/orgs/{org}/profiles/{profile}/connections/{connection}/code",
            post(code),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope};
    use botbook_store::Store;
    use tower::ServiceExt;
    #[tokio::test]
    async fn connection_routes_enforce_owner_and_report_actual_unavailable_platform() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let other = db
            .create_user(
                &owner,
                "admin",
                &Secret::new("admin test password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let profile = db
            .create_profile(&owner, "personal", DriverKind::CodexCli, false)
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/profiles/{}/connections", profile.id);
        let req = |token: &Secret| {
            Request::builder()
                .method("POST")
                .uri(&path)
                .header("authorization", format!("Bearer {}", token.expose()))
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            app.clone().oneshot(req(&other)).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        let response = app.oneshot(req(&token)).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let body = to_bytes(response.into_body(), 65536).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"],
            "sandbox_unavailable"
        );
        assert!(!std::str::from_utf8(&body).unwrap().contains(token.expose()));
    }
}
