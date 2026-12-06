//! Browser integration uses explicit origins and the same bearer authentication as other clients.
use super::identity::{self, Login, TokenResponse};
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use botbook_core::{Error, Result, Role, Scope, Uuid};
use serde::Serialize;
use std::{io::Read, time::Duration};
use tower_http::cors::{AllowOrigin, CorsLayer};
use url::Url;
use utoipa::ToSchema;

/// Construct CORS policy from canonical HTTP(S) origins such as `https://ui.example` or
/// `http://localhost:5173`. An empty list leaves cross-origin access disabled. Supply only origins,
/// without trailing slashes, paths, credentials, query strings, fragments or wildcards.
///
/// Browser clients send the bearer token explicitly and use `credentials: "omit"`; cookie-based
/// authentication is not enabled. CORS grants permission to read responses, never authentication.
pub fn cors_layer(allowed_origins: &[String]) -> Result<CorsLayer> {
    if allowed_origins.len() > 32 {
        return Err(Error::InvalidInput);
    }
    if allowed_origins.is_empty() {
        return Ok(CorsLayer::new());
    }
    let origins = allowed_origins
        .iter()
        .map(|origin| {
            if origin.len() > 2048 || origin.contains('*') {
                return Err(Error::InvalidInput);
            }
            let parsed = Url::parse(origin).map_err(|_| Error::InvalidInput)?;
            if !matches!(parsed.scheme(), "http" | "https")
                || parsed.origin().ascii_serialization() != *origin
            {
                return Err(Error::InvalidInput);
            }
            HeaderValue::from_str(origin).map_err(|_| Error::InvalidInput)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::HEAD,
            Method::POST,
            Method::PUT,
            Method::DELETE,
        ])
        .allow_headers([
            header::ACCEPT,
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            HeaderName::from_static("idempotency-key"),
            HeaderName::from_static("last-event-id"),
            HeaderName::from_static("x-organization-id"),
        ])
        .expose_headers([
            HeaderName::from_static("x-organization-id"),
            HeaderName::from_static("x-request-id"),
            HeaderName::from_static("x-trusted-device"),
        ])
        .max_age(Duration::from_secs(300)))
}

/// Resolve only locally published non-secret primary organization metadata. The lookup remains
/// tracked if a disconnected browser drops its handler while blocking filesystem work is issued.
async fn primary_organization(store: botbook_store::Store) -> std::result::Result<Uuid, ApiError> {
    let reservation = store.api_operation()?;
    tokio::task::spawn_blocking(move || {
        let _reservation = reservation;
        let file = std::fs::File::open(store.root().join("organization.json"))
            .map_err(|_| Error::Storage)?;
        if !file.metadata().map_err(|_| Error::Storage)?.is_file() {
            return Err(Error::Storage);
        }
        let mut bytes = Vec::new();
        file.take(1025)
            .read_to_end(&mut bytes)
            .map_err(|_| Error::Storage)?;
        if bytes.len() > 1024 {
            return Err(Error::Storage);
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::Storage)
    })
    .await
    .map_err(|_| Error::Storage)?
    .map_err(Into::into)
}

#[utoipa::path(post,path="/v1/auth/login",request_body=Login,responses((status=200,body=TokenResponse,headers(("X-Organization-ID"=Uuid,description="Authenticated organization identifier"))),(status=400),(status=401),(status=429),(status=500),(status=503)))]
pub(super) async fn login(
    State(state): State<ApiState>,
    body: std::result::Result<Json<Login>, axum::extract::rejection::JsonRejection>,
) -> std::result::Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let org = primary_organization(state.store.clone()).await?;
    // Reuse the exact password/MFA validation, persistent budgets and bounded Argon2 semaphore.
    let mut response = identity::login(State(state), Path(org), Ok(Json(body))).await?;
    response.headers_mut().insert(
        HeaderName::from_static("x-organization-id"),
        HeaderValue::from_str(&org.to_string()).map_err(|_| Error::Storage)?,
    );
    Ok(response)
}

#[derive(Serialize, ToSchema)]
pub struct BrowserActor {
    pub user_id: Uuid,
    pub role: Role,
    /// Effective token scope; UI permissions must account for both this and the actor's role.
    pub scope: Scope,
}
#[derive(Serialize, ToSchema)]
pub struct BrowserOrganization {
    pub id: Uuid,
    pub name: String,
}
#[derive(Serialize, ToSchema)]
pub struct BrowserIdentity {
    pub actor: BrowserActor,
    pub organization: BrowserOrganization,
}

#[utoipa::path(get,path="/v1/orgs/{org}/auth/me",params(("org"=Uuid,Path)),responses((status=200,body=BrowserIdentity),(status=401),(status=403),(status=404),(status=503)),security(("bearer"=[])))]
pub(super) async fn me(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> std::result::Result<Response, ApiError> {
    let identity = db(state.store, org, bearer(&headers)?, |db, actor| {
        actor.read(true)?;
        let (id, name) = db.organization(&actor)?;
        Ok(BrowserIdentity {
            actor: BrowserActor {
                user_id: actor.user_id,
                role: actor.role,
                scope: actor.scope,
            },
            organization: BrowserOrganization { id, name },
        })
    })
    .await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(identity)).into_response())
}

#[derive(Serialize, ToSchema)]
pub struct SetupStatus {
    pub initialized: bool,
}

#[derive(serde::Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WebSetupRequest {
    pub organization: String,
    pub username: String,
    #[schema(value_type=String,format=Password,write_only)]
    pub password: botbook_core::Secret,
    /// One-time secret the daemon prints to its log while the organization is not yet created.
    #[schema(value_type=String,format=Password,write_only)]
    pub setup_token: botbook_core::Secret,
}

/// Secret for the first-run wizard: random per process, shown only in the daemon's own log.
pub fn setup_token() -> &'static str {
    static TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TOKEN.get_or_init(|| format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()))
}

#[derive(Serialize, ToSchema)]
pub struct WebSetupResponse {
    pub organization_id: Uuid,
    pub token: String,
}

#[utoipa::path(get,path="/v1/setup/status",responses((status=200,body=SetupStatus)))]
pub(super) async fn setup_status(State(state): State<ApiState>) -> Json<SetupStatus> {
    let initialized = state.store.root().join("organization.json").is_file();
    Json(SetupStatus { initialized })
}

#[utoipa::path(post,path="/v1/setup/initialize",request_body=WebSetupRequest,responses((status=201,body=WebSetupResponse),(status=400),(status=401),(status=409),(status=500)))]
pub(super) async fn setup_initialize(
    State(state): State<ApiState>,
    body: std::result::Result<Json<WebSetupRequest>, axum::extract::rejection::JsonRejection>,
) -> std::result::Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    // HMAC verification compares in constant time.
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, setup_token().as_bytes());
    let expected = ring::hmac::sign(&key, setup_token().as_bytes());
    if ring::hmac::verify(
        &key,
        body.setup_token.expose().as_bytes(),
        expected.as_ref(),
    )
    .is_err()
    {
        return Err(Error::Unauthorized.into());
    }
    let store = state.store.clone();
    let reservation = store.api_operation()?;
    let (org, token) =
        tokio::task::spawn_blocking(move || -> Result<(Uuid, botbook_core::Secret)> {
            use std::io::Write;
            let _reservation = reservation;
            // Serialize bootstrap so a concurrent loser never creates an organization database.
            static BOOTSTRAP: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _serial = BOOTSTRAP.lock().map_err(|_| Error::Storage)?;
            let destination = store.root().join("organization.json");
            if std::fs::symlink_metadata(&destination).is_ok() {
                return Err(Error::Conflict);
            }
            let (org, token) =
                store.bootstrap(&body.organization, &body.username, &body.password)?;
            let bytes = serde_json::to_vec(&org).map_err(|_| Error::Storage)?;
            let temporary = store.root().join(format!(".organization-{org}.tmp"));
            let outcome = (|| -> Result<()> {
                let mut options = std::fs::OpenOptions::new();
                options.create_new(true).write(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(&temporary).map_err(|_| Error::Storage)?;
                file.write_all(&bytes).map_err(|_| Error::Storage)?;
                file.sync_all().map_err(|_| Error::Storage)?;
                std::fs::hard_link(&temporary, &destination).map_err(|err| {
                    if err.kind() == std::io::ErrorKind::AlreadyExists {
                        Error::Conflict
                    } else {
                        Error::Storage
                    }
                })?;
                Ok(())
            })();
            let _ = std::fs::remove_file(&temporary);
            outcome?;
            Ok((org, token))
        })
        .await
        .map_err(|_| Error::Storage)??;

    let mut response = (
        axum::http::StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(WebSetupResponse {
            organization_id: org,
            token: token.expose().to_owned(),
        }),
    )
        .into_response();
    response.headers_mut().insert(
        HeaderName::from_static("x-organization-id"),
        HeaderValue::from_str(&org.to_string()).map_err(|_| Error::Storage)?,
    );
    Ok(response)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/setup/status", get(setup_status))
        .route("/v1/setup/initialize", post(setup_initialize))
        .route("/v1/auth/login", post(login))
        .route("/v1/orgs/{org}/auth/me", get(me))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::Secret;
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    fn fixture() -> (tempfile::TempDir, Store, Uuid, Secret) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Browser organization",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        (dir, store, org, token)
    }

    #[tokio::test]
    async fn first_run_setup_requires_the_one_time_token_and_runs_once() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::router(Store::new(dir.path()).unwrap());
        let post = |token: &str| {
            Request::builder()
                .method("POST")
                .uri("/v1/setup/initialize")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"organization":"Org","username":"owner","password":"owner test password","setup_token":token}).to_string(),
                ))
                .unwrap()
        };
        let denied = app.clone().oneshot(post("wrong")).await.unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        assert!(!dir.path().join("organization.json").exists());
        let ok = app.clone().oneshot(post(setup_token())).await.unwrap();
        assert_eq!(ok.status(), StatusCode::CREATED);
        let again = app.oneshot(post(setup_token())).await.unwrap();
        assert_eq!(again.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn browser_login_needs_only_base_url_and_returns_authenticated_organization() {
        let (_dir, store, org, _bootstrap) = fixture();
        std::fs::write(
            store.root().join("organization.json"),
            serde_json::to_vec(&org).unwrap(),
        )
        .unwrap();
        let origin = "http://localhost:5173";
        let app = crate::router(store).layer(cors_layer(&[origin.into()]).unwrap());
        let request = |password: &str| {
            Request::builder()
                .method(Method::POST)
                .uri("/v1/auth/login")
                .header(header::ORIGIN, origin)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"username": "owner", "password": password}).to_string(),
                ))
                .unwrap()
        };
        let denied = app
            .clone()
            .oneshot(request("incorrect password"))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        assert!(!denied.headers().contains_key("x-organization-id"));
        let response = app
            .clone()
            .oneshot(request("owner test password"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(response.headers()["x-organization-id"], org.to_string());
        assert_eq!(
            response.headers()[header::ACCESS_CONTROL_EXPOSE_HEADERS],
            "x-organization-id,x-request-id,x-trusted-device"
        );
        let session: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        assert!(session["info"]["id"].is_string());
        let token = session["token"].as_str().unwrap();
        let identity = app
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/orgs/{org}/auth/me"))
                    .header(header::ORIGIN, origin)
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(identity.status(), StatusCode::OK);
        let identity: Value =
            serde_json::from_slice(&to_bytes(identity.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(identity["organization"]["id"], org.to_string());
        assert_eq!(identity["actor"]["user_id"], session["info"]["user_id"]);
    }

    #[tokio::test]
    async fn uninitialized_or_invalid_primary_metadata_returns_generic_nonsecret_error() {
        let (_dir, store, _org, _bootstrap) = fixture();
        let app = crate::router(store.clone());
        let request = || {
            Request::builder()
                .method(Method::POST)
                .uri("/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"owner","password":"owner test password"}"#,
                ))
                .unwrap()
        };
        for contents in [None, Some("not a UUID".to_string()), Some("x".repeat(1025))] {
            if let Some(contents) = contents {
                std::fs::write(store.root().join("organization.json"), contents).unwrap();
            }
            let response = app.clone().oneshot(request()).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            assert!(!response.headers().contains_key("x-organization-id"));
            let error: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap())
                    .unwrap();
            assert_eq!(error, json!({"error": "storage_error"}));
        }
    }

    #[tokio::test]
    async fn identity_requires_live_tenant_token_and_never_returns_credentials() {
        let (_dir, store, org, token) = fixture();
        let principal = store.open(org).unwrap().authenticate(&token).unwrap();
        let (other_org, _) = store
            .bootstrap(
                "Other organization",
                "other",
                &Secret::new("other test password".into()),
            )
            .unwrap();
        let app = crate::router(store.clone());
        let request = |org: Uuid, bearer: Option<&Secret>| {
            let builder = Request::builder().uri(format!("/v1/orgs/{org}/auth/me"));
            let builder = if let Some(token) = bearer {
                builder.header(header::AUTHORIZATION, format!("Bearer {}", token.expose()))
            } else {
                builder
            };
            builder.body(Body::empty()).unwrap()
        };
        let anonymous = app.clone().oneshot(request(org, None)).await.unwrap();
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        let foreign = app
            .clone()
            .oneshot(request(other_org, Some(&token)))
            .await
            .unwrap();
        assert_eq!(foreign.status(), StatusCode::UNAUTHORIZED);
        let response = app
            .clone()
            .oneshot(request(org, Some(&token)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        let data: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            data,
            json!({
                "actor": {"user_id": principal.user_id, "role": "owner", "scope": "admin"},
                "organization": {"id": org, "name": "Browser organization"}
            })
        );
        let text = std::str::from_utf8(&body).unwrap();
        assert!(!text.contains(token.expose()));
        assert!(!text.contains("hash"));
        store
            .open(org)
            .unwrap()
            .revoke_token(&principal, principal.token_id)
            .unwrap();
        let revoked = app.oneshot(request(org, Some(&token))).await.unwrap();
        assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn identity_reports_effective_read_scope_and_read_only_role() {
        let (_dir, store, org, token) = fixture();
        let mut database = store.open(org).unwrap();
        let owner = database.authenticate(&token).unwrap();
        let read = database.create_token(&owner, Scope::Read, 600).unwrap();
        let reader = database
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader test password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let app = crate::router(store);
        for (token, expected_role) in [(read.token, "owner"), (reader, "reader")] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/v1/orgs/{org}/auth/me"))
                        .header(header::AUTHORIZATION, format!("Bearer {}", token.expose()))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let data: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap())
                    .unwrap();
            assert_eq!(data["actor"]["role"], expected_role);
            assert_eq!(data["actor"]["scope"], "read");
        }
    }

    fn preflight(org: Uuid, origin: &str, method: &str, headers: &str) -> Request<Body> {
        Request::builder()
            .method(Method::OPTIONS)
            .uri(format!("/v1/orgs/{org}/auth/login"))
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, method)
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, headers)
            .body(Body::empty())
            .unwrap()
    }

    #[tokio::test]
    async fn cors_defaults_off_and_only_admits_exact_configured_origins() {
        let (_dir, store, org, token) = fixture();
        let origin = "http://localhost:5173";
        let disabled = crate::router(store.clone()).layer(cors_layer(&[]).unwrap());
        let response = disabled
            .oneshot(preflight(org, origin, "POST", "content-type"))
            .await
            .unwrap();
        assert!(
            !response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );
        let app = crate::router(store)
            .layer(cors_layer(&[origin.into(), "https://ui.example".into()]).unwrap());
        let allowed = app
            .clone()
            .oneshot(preflight(
                org,
                origin,
                "POST",
                "authorization,content-type,idempotency-key,last-event-id,x-organization-id",
            ))
            .await
            .unwrap();
        assert_eq!(allowed.status(), StatusCode::OK);
        assert_eq!(
            allowed.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            origin
        );
        assert!(
            !allowed
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
        );
        let methods = allowed.headers()[header::ACCESS_CONTROL_ALLOW_METHODS]
            .to_str()
            .unwrap();
        assert!(methods.contains("POST"));
        assert!(methods.contains("PUT"));
        let headers = allowed.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS]
            .to_str()
            .unwrap();
        for required in [
            "authorization",
            "content-type",
            "idempotency-key",
            "last-event-id",
            "x-organization-id",
        ] {
            assert!(headers.contains(required));
        }
        for rejected in [
            "http://localhost:5174",
            "https://localhost:5173",
            "http://localhost:5173.evil.example",
            "https://ui.example.evil.example",
            "null",
        ] {
            let response = app
                .clone()
                .oneshot(preflight(org, rejected, "POST", "content-type"))
                .await
                .unwrap();
            assert!(
                !response
                    .headers()
                    .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            );
        }
        let anonymous = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/orgs/{org}/auth/me"))
                    .header(header::ORIGIN, origin)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            anonymous.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            origin
        );
        let authenticated = app
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/orgs/{org}/auth/me"))
                    .header(header::ORIGIN, origin)
                    .header(header::AUTHORIZATION, format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(authenticated.status(), StatusCode::OK);
        assert_eq!(
            authenticated.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            origin
        );
    }

    #[test]
    fn cors_rejects_wildcards_opaque_origins_and_full_urls() {
        for invalid in [
            "*",
            "null",
            "",
            "file:///ui",
            "ftp://ui.example",
            "https://*.example",
            "https://ui.example/",
            "https://ui.example/path",
            "https://user:pass@ui.example",
            "https://ui.example?key=x",
            "https://ui.example#fragment",
            "https://ui.example:443",
            " https://ui.example",
            "https://ui.example\r\nX-Test: yes",
        ] {
            assert!(
                matches!(cors_layer(&[invalid.into()]), Err(Error::InvalidInput)),
                "{invalid:?}"
            );
        }
        assert!(cors_layer(&vec!["https://ui.example".into(); 33]).is_err());
        assert!(cors_layer(&["http://[::1]:5173".into()]).is_ok());
    }

    #[test]
    fn openapi_documents_identity_and_bearer_security() {
        let spec = crate::openapi();
        let login = &spec["paths"]["/v1/auth/login"]["post"];
        assert!(login["security"].is_null());
        assert!(
            login["responses"]["200"]["headers"]
                .get("X-Organization-ID")
                .is_some()
        );
        let operation = &spec["paths"]["/v1/orgs/{org}/auth/me"]["get"];
        assert_eq!(operation["security"], json!([{"bearer": []}]));
        assert!(operation["responses"].get("200").is_some());
        assert!(operation["responses"].get("401").is_some());
        assert_eq!(
            spec["components"]["securitySchemes"]["bearer"]["scheme"],
            "bearer"
        );
        assert!(
            spec["components"]["schemas"]
                .get("BrowserIdentity")
                .is_some()
        );
        let artifact_upload = &spec["paths"]["/v1/orgs/{org}/artifacts"]["post"];
        assert_eq!(artifact_upload["security"], json!([{"bearer": []}]));
        assert!(
            artifact_upload["requestBody"]["content"]
                .get("application/octet-stream")
                .is_some()
        );
        assert!(spec["paths"]["/v1/orgs/{org}/artifacts/{sha256}"]["get"].is_object());
        assert!(
            spec["components"]["schemas"]
                .get("ArtifactUpload")
                .is_some()
        );
        let pricing = &spec["paths"]["/v1/orgs/{org}/profiles/{profile}/pricing"];
        assert_eq!(pricing["get"]["security"], json!([{"bearer": []}]));
        assert_eq!(pricing["put"]["security"], json!([{"bearer": []}]));
        for schema in [
            "ProfileTokenPricing",
            "TokenPriceRates",
            "TokenPriceSnapshot",
            "SetProfileTokenPricing",
        ] {
            assert!(spec["components"]["schemas"].get(schema).is_some());
        }
        assert!(
            spec["components"]["schemas"]
                .get("ArtifactUpload")
                .is_some()
        );
    }
}
