use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use botbook_core::{Error, Scope, Secret, TokenGrant, TokenInfo, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Login {
    username: String,
    #[schema(value_type=String,format=Password,write_only)]
    password: Secret,
    #[serde(default)]
    #[schema(value_type=Option<String>,write_only)]
    code: Option<Secret>,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateToken {
    scope: Scope,
    lifetime_seconds: i64,
}
#[derive(Serialize, ToSchema)]
pub struct TokenResponse {
    pub(super) token: String,
    pub(super) info: TokenInfo,
}
fn grant_response(grant: TokenGrant) -> Response {
    (
        [("cache-control", "no-store")],
        Json(TokenResponse {
            token: grant.token.expose().to_owned(),
            info: grant.info,
        }),
    )
        .into_response()
}
#[utoipa::path(post,path="/v1/orgs/{org}/auth/login",params(("org"=Uuid,Path)),request_body=Login,responses((status=200,body=TokenResponse),(status=401),(status=429)))]
pub(super) async fn login(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    body: Result<Json<Login>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    // Bound simultaneous memory-hard hashes; do not queue an unbounded number of expensive jobs.
    let permit = state
        .login_slots
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    let reservation = state.store.api_operation()?;
    let grant = tokio::task::spawn_blocking(move || {
        let _reservation = reservation;
        let _permit = permit;
        state
            .store
            .open(org)?
            .login_with_factor(&body.username, &body.password, body.code.as_ref())
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(grant_response(grant))
}
#[utoipa::path(get,path="/v1/orgs/{org}/tokens",params(("org"=Uuid,Path)),responses((status=200,body=Vec<TokenInfo>),(status=401)),security(("bearer"=[])))]
pub(super) async fn list_tokens(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<TokenInfo>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.tokens(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/tokens",params(("org"=Uuid,Path)),request_body=CreateToken,responses((status=200,body=TokenResponse),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn create_token(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateToken>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let grant = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_token(&actor, body.scope, body.lifetime_seconds)
    })
    .await?;
    Ok(grant_response(grant))
}
#[utoipa::path(post,path="/v1/orgs/{org}/tokens/rotate",params(("org"=Uuid,Path)),responses((status=200,body=TokenResponse),(status=401)),security(("bearer"=[])))]
pub(super) async fn rotate(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    Ok(grant_response(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.rotate_token(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(delete,path="/v1/orgs/{org}/tokens/{token}",params(("org"=Uuid,Path),("token"=Uuid,Path)),responses((status=204),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn revoke(
    State(state): State<ApiState>,
    Path((org, token)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.revoke_token(&actor, token)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[utoipa::path(post,path="/v1/orgs/{org}/auth/logout",params(("org"=Uuid,Path)),responses((status=204),(status=401)),security(("bearer"=[])))]
pub(super) async fn logout(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, |db, actor| {
        db.revoke_token(&actor, actor.token_id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateUser {
    username: String,
    #[schema(value_type=String,format=Password,write_only)]
    password: Secret,
    role: botbook_core::Role,
    scope: Scope,
}

#[derive(Serialize, ToSchema)]
pub struct CreatedUser {
    username: String,
    role: botbook_core::Role,
    scope: Scope,
}

#[derive(Serialize, ToSchema)]
pub struct UserItem {
    id: Uuid,
    username: String,
    role: botbook_core::Role,
}

#[utoipa::path(get,path="/v1/orgs/{org}/users",params(("org"=Uuid,Path)),responses((status=200,body=Vec<UserItem>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list_users(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<UserItem>>, ApiError> {
    let users = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.list_users(&actor)
    })
    .await?;
    Ok(Json(
        users
            .into_iter()
            .map(|u| UserItem {
                id: u.id,
                username: u.username,
                role: u.role,
            })
            .collect(),
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/users",params(("org"=Uuid,Path)),request_body=CreateUser,responses((status=201,body=CreatedUser),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_user(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateUser>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<CreatedUser>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let username = body.username.trim().to_owned();
    let role = body.role;
    let scope = body.scope;
    let u2 = username.clone();
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_user(&actor, &u2, &body.password, role, scope)
            .map(|_| ())
    })
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedUser {
            username,
            role,
            scope,
        }),
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/auth/login", post(login))
        .route("/v1/orgs/{org}/auth/logout", post(logout))
        .route("/v1/orgs/{org}/users", get(list_users).post(create_user))
        .route("/v1/orgs/{org}/tokens", get(list_tokens).post(create_token))
        .route("/v1/orgs/{org}/tokens/rotate", post(rotate))
        .route("/v1/orgs/{org}/tokens/{token}", delete(revoke))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;
    #[tokio::test]
    async fn login_token_lifecycle_is_authenticated_and_secrets_are_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, _) = store
            .bootstrap("Test", "owner", &Secret::new("password for tests".into()))
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}");
        let login = Request::builder()
            .method("POST")
            .uri(format!("{path}/auth/login"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"username":"owner","password":"password for tests"}).to_string(),
            ))
            .unwrap();
        let response = app.clone().oneshot(login).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let grant: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
        let token = grant["token"].as_str().unwrap();
        let make = |method: &str, suffix: &str, body: &str, token: &str| {
            Request::builder()
                .method(method)
                .uri(format!("{path}{suffix}"))
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(body.to_owned()))
                .unwrap()
        };
        let created = app
            .clone()
            .oneshot(make(
                "POST",
                "/tokens",
                r#"{"scope":"read","lifetime_seconds":600}"#,
                token,
            ))
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::OK);
        let issued: Value =
            serde_json::from_slice(&to_bytes(created.into_body(), 65536).await.unwrap()).unwrap();
        let read = issued["token"].as_str().unwrap();
        let denied = app
            .clone()
            .oneshot(make(
                "POST",
                "/tokens",
                r#"{"scope":"admin","lifetime_seconds":600}"#,
                read,
            ))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        let response = app
            .clone()
            .oneshot(make("GET", "/tokens", "", token))
            .await
            .unwrap();
        let list = String::from_utf8(
            to_bytes(response.into_body(), 65536)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!list.contains(token));
        assert!(!list.contains(read));
        assert!(!list.contains("hash"));
        let rotated = app
            .clone()
            .oneshot(make("POST", "/tokens/rotate", "", read))
            .await
            .unwrap();
        assert_eq!(rotated.status(), StatusCode::OK);
        assert_eq!(
            app.clone()
                .oneshot(make("GET", "/tokens", "", read))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            app.clone()
                .oneshot(make("POST", "/auth/logout", "", token))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            app.clone()
                .oneshot(make("GET", "/tokens", "", token))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
}
