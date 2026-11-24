//! Router-only endpoint configuration tests. No provider client or login is started.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use botbook_core::{DriverKind, Role, Scope, Secret, Uuid};
use botbook_store::Store;
use serde_json::{Value, json};
use tower::ServiceExt;

struct Fixture {
    _directory: tempfile::TempDir,
    store: Store,
    org: Uuid,
    owner: Secret,
    profile: Uuid,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner) = store
            .bootstrap(
                "Endpoint fixture",
                "owner",
                &Secret::new("synthetic owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&owner).unwrap();
        let profile = db
            .create_profile(&actor, "endpoint", DriverKind::OpenAiEndpoint, false)
            .unwrap()
            .id;
        Self {
            _directory: directory,
            store,
            org,
            owner,
            profile,
        }
    }
    fn path(&self, suffix: &str) -> String {
        format!("/v1/orgs/{}/profiles/{}{suffix}", self.org, self.profile)
    }
    fn user(&self, name: &str, role: Role, scope: Scope) -> Secret {
        let mut db = self.store.open(self.org).unwrap();
        let actor = db.authenticate(&self.owner).unwrap();
        db.create_user(
            &actor,
            name,
            &Secret::new("synthetic user password".into()),
            role,
            scope,
        )
        .unwrap()
    }
}
async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: Option<&Secret>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {}", token.expose()));
    }
    let body = if let Some(body) = body {
        request = request.header("content-type", "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}
fn local(revision: u64) -> Value {
    json!({"origin":"http://127.0.0.1:1234/","model":"fixture model","source":"local","expected_revision":revision})
}
fn api(revision: u64) -> Value {
    json!({"origin":"https://api.example.test/","model":"fixture model","source":"api_key","expected_revision":revision})
}
fn assert_no_secret(body: &Value, secret: &str) {
    assert!(!body.to_string().contains(secret));
    assert!(body.get("api_key").is_none());
}
#[tokio::test]
async fn endpoint_defaults_off_and_runtime_reports_configuration_without_provider_health() {
    let fixture = Fixture::new();
    let app = crate::router(fixture.store.clone());
    let path = fixture.path("/endpoint");
    let runtime = fixture.path("/runtime");
    let (status, body) = call(
        &app,
        "POST",
        &fixture.path("/connections"),
        Some(&fixture.owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "invalid_input");
    let (status, body) = call(&app, "GET", &path, Some(&fixture.owner), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
    let (status, body) = call(&app, "GET", &runtime, Some(&fixture.owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["requires_sandbox"], false);
    assert_eq!(body["status_source"], "endpoint_configuration");
    assert_eq!(body["execution_available"], false);
    assert_eq!(body["unavailable_reason"], "endpoint_not_configured");
    assert!(body["logged_in"].is_null() && body["subscription"].is_null());
    let (status, disabled) = call(&app, "PUT", &path, Some(&fixture.owner), Some(local(0))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["origin"], "http://127.0.0.1:1234");
    assert_eq!(disabled["enabled"], false);
    assert_eq!(disabled["api_key_opt_in"], false);
    assert_eq!(disabled["api_key_configured"], false);
    assert_eq!(disabled["revision"], 1);
    let (status, read) = call(&app, "GET", &path, Some(&fixture.owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read, disabled);
    let (_, body) = call(&app, "GET", &runtime, Some(&fixture.owner), None).await;
    assert_eq!(body["execution_available"], false);
    assert_eq!(body["unavailable_reason"], "endpoint_disabled");
    assert_eq!(body["requires_sandbox"], false);
    assert_eq!(body["status_source"], "endpoint_configuration");
    let mut enabled = local(1);
    enabled["enabled"] = json!(true);
    assert_eq!(
        call(&app, "PUT", &path, Some(&fixture.owner), Some(enabled))
            .await
            .0,
        StatusCode::OK
    );
    let (status, body) = call(&app, "GET", &runtime, Some(&fixture.owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["execution_available"], true);
    assert!(body["unavailable_reason"].is_null());
    assert_eq!(body["requires_sandbox"], false);
    assert_eq!(body["status_source"], "endpoint_configuration");
    for field in ["logged_in", "subscription"] {
        assert!(body[field].is_null());
    }
    for field in ["healthy", "reachable", "provider_health", "provider_ready"] {
        assert!(body.get(field).is_none());
    }
    fixture
        .store
        .open(fixture.org)
        .unwrap()
        .verify_audit()
        .unwrap();
}
#[tokio::test]
async fn endpoint_routes_require_current_owner_and_write_scope() {
    let fixture = Fixture::new();
    let other = fixture.user("other-admin", Role::Admin, Scope::Admin);
    let reader = fixture.user("reader", Role::Reader, Scope::Read);
    let guest = fixture.user("guest", Role::Guest, Scope::Read);
    let mut db = fixture.store.open(fixture.org).unwrap();
    let owner = db.authenticate(&fixture.owner).unwrap();
    let read = db.create_token(&owner, Scope::Read, 600).unwrap();
    let write = db.create_token(&owner, Scope::Write, 600).unwrap();
    let app = crate::router(fixture.store.clone());
    let path = fixture.path("/endpoint");
    assert_eq!(
        call(&app, "PUT", &path, Some(&write.token), Some(local(0)))
            .await
            .0,
        StatusCode::OK
    );
    for (token, status) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(&other), StatusCode::FORBIDDEN),
        (Some(&reader), StatusCode::FORBIDDEN),
        (Some(&guest), StatusCode::FORBIDDEN),
    ] {
        assert_eq!(call(&app, "GET", &path, token, None).await.0, status);
        assert_eq!(
            call(&app, "PUT", &path, token, Some(local(1))).await.0,
            status
        );
        assert_eq!(
            call(&app, "GET", &fixture.path("/runtime"), token, None)
                .await
                .0,
            status
        );
    }
    assert_eq!(
        call(&app, "GET", &path, Some(&read.token), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "PUT", &path, Some(&read.token), Some(local(1)))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &fixture.path("/runtime"),
            Some(&read.token),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    db.revoke_token(&owner, write.info.id).unwrap();
    assert_eq!(
        call(&app, "GET", &path, Some(&write.token), None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "PUT", &path, Some(&write.token), Some(local(1)))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    db.verify_audit().unwrap();
}
#[tokio::test]
async fn api_key_spending_is_explicit_and_missing_key_clears_full_replacement() {
    let fixture = Fixture::new();
    let app = crate::router(fixture.store.clone());
    let path = fixture.path("/endpoint");
    let (status, body) = call(&app, "PUT", &path, Some(&fixture.owner), Some(api(0))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["enabled"], false);
    assert_eq!(body["api_key_configured"], false);
    assert_eq!(body["api_key_opt_in"], false);
    const KEY: &str = "synthetic-api-key-never-return";
    let mut missing = api(1);
    missing["enabled"] = json!(true);
    let mut no_consent = missing.clone();
    no_consent["api_key"] = json!(KEY);
    let mut no_key = missing.clone();
    no_key["api_key_opt_in"] = json!(true);
    for request in [missing, no_consent, no_key] {
        let (status, body) = call(&app, "PUT", &path, Some(&fixture.owner), Some(request)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"], "forbidden");
        assert_no_secret(&body, KEY);
    }
    let mut enabled = api(1);
    enabled["enabled"] = json!(true);
    enabled["api_key_opt_in"] = json!(true);
    enabled["api_key"] = json!(KEY);
    let (status, body) = call(&app, "PUT", &path, Some(&fixture.owner), Some(enabled)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["revision"], 2);
    assert_eq!(body["enabled"], true);
    assert_eq!(body["api_key_configured"], true);
    assert_no_secret(&body, KEY);
    let (status, body) = call(&app, "GET", &path, Some(&fixture.owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_no_secret(&body, KEY);
    let (status, body) = call(&app, "PUT", &path, Some(&fixture.owner), Some(api(2))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["revision"], 3);
    assert_eq!(body["enabled"], false);
    assert_eq!(body["api_key_configured"], false);
    assert_no_secret(&body, KEY);
    let (_, body) = call(&app, "GET", &path, Some(&fixture.owner), None).await;
    assert_eq!(body["api_key_configured"], false);
    assert_no_secret(&body, KEY);
}
#[tokio::test]
async fn endpoint_revision_and_strict_json_errors_never_reflect_secret_input() {
    let fixture = Fixture::new();
    let app = crate::router(fixture.store.clone());
    let path = fixture.path("/endpoint");
    assert_eq!(
        call(&app, "PUT", &path, Some(&fixture.owner), Some(local(0)))
            .await
            .0,
        StatusCode::OK
    );
    const KEY: &str = "synthetic-secret-error-input";
    let mut stale = local(0);
    stale["api_key"] = json!(KEY);
    let (status, body) = call(&app, "PUT", &path, Some(&fixture.owner), Some(stale)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "conflict");
    assert_no_secret(&body, KEY);
    let mut unknown = local(1);
    unknown["api_key"] = json!(KEY);
    unknown["unrecognized"] = json!(KEY);
    let mut invalid_origin = local(1);
    invalid_origin["origin"] = json!(format!("https://{KEY}@api.example.test"));
    let mut invalid_key = local(1);
    invalid_key["api_key"] = json!(format!("{KEY}\n"));
    for request in [unknown, invalid_origin, invalid_key] {
        let (status, body) = call(&app, "PUT", &path, Some(&fixture.owner), Some(request)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_input");
        assert_no_secret(&body, KEY);
    }
    let (_, body) = call(&app, "GET", &path, Some(&fixture.owner), None).await;
    assert_eq!(body["revision"], 1);
    assert_eq!(body["api_key_configured"], false);
}
#[test]
fn endpoint_openapi_marks_credentials_write_only_and_metadata_has_no_credential_field() {
    let document = crate::openapi();
    let path = &document["paths"]["/v1/orgs/{org}/profiles/{profile}/endpoint"];
    assert!(path["get"].is_object() && path["put"].is_object());
    let request = &document["components"]["schemas"]["ConfigureEndpoint"]["properties"];
    assert_eq!(request["api_key"]["writeOnly"], true);
    assert_eq!(request["api_key"]["format"], "password");
    let metadata = &document["components"]["schemas"]["EndpointView"]["properties"];
    assert!(metadata.is_object());
    assert!(metadata.get("api_key").is_none());
    assert!(metadata.get("api_key_configured").is_some());
}
