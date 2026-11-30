//! Owner-only cross-machine diagnostics and a dedicated, bounded ingest capability.
use super::{ApiError, ApiState, bearer, db, metrics::ApiMetrics};
use axum::{
    Json, Router,
    extract::{
        MatchedPath, Path, Query, Request, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use botbook_core::{Error, Secret, Uuid, diagnostics::*};
use botbook_store::{Store, diagnostic_forwarding::DiagnosticTargetUpdate};
use serde::Deserialize;
use serde_json::{Value, json};
use utoipa::ToSchema;
static LOG_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);
static INGEST_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

pub(super) fn panic_response(_: Box<dyn std::any::Any + Send>) -> Response {
    ApiError::from(Error::Storage).into_response()
}
pub(super) async fn observe(
    State((store, metrics)): State<(Store, std::sync::Arc<ApiMetrics>)>,
    request: Request,
    next: Next,
) -> Response {
    // Signed Discord ingress deliberately has no persistent request diagnostics: invalid or
    // unsupported unauthenticated packets must not create database side effects.
    if request.uri().path() == "/v1/discord/interactions" {
        return next.run(request).await;
    }
    let id = Uuid::new_v4();
    let request_method = request.method().clone();
    let method = match request.method().as_str() {
        "GET" => HttpMethod::Get,
        "POST" => HttpMethod::Post,
        "PUT" => HttpMethod::Put,
        "DELETE" => HttpMethod::Delete,
        "PATCH" => HttpMethod::Patch,
        "HEAD" => HttpMethod::Head,
        "OPTIONS" => HttpMethod::Options,
        _ => HttpMethod::Other,
    };
    // Only classify the route template supplied by our router, never a raw URI/query/header.
    let path = request
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
        .unwrap_or("");
    let route = if path.contains("/diagnostics") {
        RouteClass::Diagnostics
    } else if path.contains("/auth") || path.contains("/tokens") {
        RouteClass::Authentication
    } else if path.contains("/tasks") {
        RouteClass::Tasks
    } else if path.contains("/sessions") {
        RouteClass::Sessions
    } else if path.contains("/profiles") {
        RouteClass::Profiles
    } else if path.contains("/agents") {
        RouteClass::Agents
    } else if path.contains("/collaboration") {
        RouteClass::Collaboration
    } else if path.contains("/bridges") {
        RouteClass::Bridges
    } else if path.contains("/runtime") {
        RouteClass::Runtime
    } else if path == "/health" || path == "/livez" {
        RouteClass::Health
    } else {
        RouteClass::Other
    };
    let logged_route = if path.is_empty() {
        "unmatched".to_owned()
    } else {
        path.to_owned()
    };
    let start = std::time::Instant::now();
    let is_metrics = request.uri().path() == "/metrics";
    let mut response = next.run(request).await;
    if matches!(route, RouteClass::Diagnostics) {
        response
            .headers_mut()
            .insert("cache-control", HeaderValue::from_static("no-store"));
    }
    if let Ok(value) = HeaderValue::from_str(&id.to_string()) {
        response.headers_mut().insert("x-request-id", value);
    }
    // Route template only: raw URIs, queries and headers can carry credentials.
    let failed = response.status().is_client_error() || response.status().is_server_error();
    let slow = start.elapsed() >= std::time::Duration::from_secs(2);
    let write = !matches!(
        method,
        HttpMethod::Get | HttpMethod::Head | HttpMethod::Options
    );
    // The container health check expects 401 from /health every 30 seconds.
    let probe = logged_route == "/health" && response.status() == StatusCode::UNAUTHORIZED;
    if (failed && !probe) || slow || write {
        use botbook_core::log::{Level, emit};
        let level = if response.status().is_server_error() {
            Level::Error
        } else if failed || slow {
            Level::Warn
        } else {
            Level::Info
        };
        emit(
            level,
            "http_request",
            serde_json::json!({
                "request_id": id,
                "method": method,
                "route": logged_route,
                "status": response.status().as_u16(),
                "duration_ms": start.elapsed().as_millis() as u64,
                "error": response.extensions().get::<DiagnosticError>(),
            }),
        );
    }
    if failed {
        let status = response.status().as_u16();
        let severity = if status >= 500 {
            Severity::Error
        } else {
            Severity::Warning
        };
        let error = response.extensions().get::<DiagnosticError>().copied();
        let duration_ms = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
        let diagnostics = store.diagnostics();
        if let Ok(permit) = LOG_SLOTS.try_acquire() {
            let logging = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let result = (|| {
                    let event = DiagnosticEvent {
                        id: Uuid::new_v4(),
                        node_id: diagnostics.node_id()?,
                        occurred_at: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_err(|_| Error::Storage)?
                            .as_secs()
                            .try_into()
                            .map_err(|_| Error::Storage)?,
                        kind: DiagnosticKind::HttpFailure,
                        severity,
                        error,
                        organization_id: None,
                        request_id: Some(id),
                        task_id: None,
                        route: Some(route),
                        method: Some(method),
                        status: Some(status),
                        duration_ms: Some(duration_ms),
                    };
                    diagnostics.append(&[event], false).map(|_| ())
                })();
                if result.is_err() {
                    diagnostics.mark_dropped();
                }
            })
            .await;
            if logging.is_err() {
                store.diagnostics().mark_dropped();
            }
        } else {
            diagnostics.mark_dropped();
        }
    }
    metrics.observe(
        &request_method,
        response.status(),
        start.elapsed(),
        is_metrics,
    );
    response
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Page {
    before: Option<i64>,
    limit: Option<u16>,
    node_id: Option<Uuid>,
    kind: Option<DiagnosticKind>,
    severity: Option<Severity>,
}
#[utoipa::path(get,path="/v1/orgs/{org}/diagnostics",params(("org"=Uuid,Path),("before"=Option<i64>,Query),("limit"=Option<u16>,Query),("node_id"=Option<Uuid>,Query),("kind"=Option<DiagnosticKind>,Query),("severity"=Option<Severity>,Query)),responses((status=200,body=DiagnosticPage),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Json<DiagnosticPage>, ApiError> {
    let Query(query) = query.map_err(|_| Error::InvalidInput)?;
    let store = state.store.clone();
    let result = db(state.store, org, bearer(&headers)?, move |_, actor| {
        store.require_server_owner(org, &actor)?;
        store.diagnostics().page_filtered(
            query.before,
            query.limit.unwrap_or(50),
            query.node_id,
            query.kind,
            query.severity,
        )
    })
    .await?;
    Ok(Json(result))
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Grant {
    source_node_id: Uuid,
    source_organization_id: Uuid,
    lifetime_seconds: u32,
}
#[utoipa::path(post,path="/v1/orgs/{org}/diagnostics/grants",params(("org"=Uuid,Path)),request_body=Grant,responses((status=201,body=Value),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn issue(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<Grant>, JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let store = state.store.clone();
    let result = db(state.store, org, bearer(&headers)?, move |db, actor| {
        store.require_server_owner(org, &actor)?;
        let (grant, credential) = db.issue_diagnostic_grant(
            &actor,
            body.source_node_id,
            body.source_organization_id,
            body.lifetime_seconds,
        )?;
        Ok(json!({"grant":grant,"credential":credential.expose()}))
    })
    .await?;
    Ok((
        StatusCode::CREATED,
        [("cache-control", "no-store")],
        Json(result),
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/diagnostics/grants",params(("org"=Uuid,Path)),responses((status=200,body=Value),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn grants(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let store = state.store.clone();
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            store.require_server_owner(org, &actor)?;
            serde_json::to_value(db.diagnostic_grants(&actor)?).map_err(|_| Error::Storage)
        })
        .await?,
    ))
}
#[utoipa::path(delete,path="/v1/orgs/{org}/diagnostics/grants/{grant}",params(("org"=Uuid,Path),("grant"=Uuid,Path)),responses((status=204),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn revoke(
    State(state): State<ApiState>,
    Path((org, grant)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let store = state.store.clone();
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        store.require_server_owner(org, &actor)?;
        db.revoke_diagnostic_grant(&actor, grant)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    origin: String,
    collector_node_id: Uuid,
    #[schema(value_type = String, write_only = true, format = "password")]
    credential: Secret,
    ca_pem: Option<String>,
    #[serde(default)]
    enabled: bool,
    expected_revision: i64,
}
#[utoipa::path(put,path="/v1/orgs/{org}/diagnostics/target",params(("org"=Uuid,Path)),request_body=Target,responses((status=200,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn configure(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<Target>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let store = state.store.clone();
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            store.require_server_owner(org, &actor)?;
            // Parse public certificate settings before persisting; building a client sends nothing.
            let _validation = botbook_channels::diagnostics::DiagnosticCollector::new(
                &body.origin,
                body.collector_node_id,
                body.credential.clone(),
                body.ca_pem.as_deref().map(str::as_bytes),
            )?;
            serde_json::to_value(db.set_diagnostic_target(
                &actor,
                org,
                &DiagnosticTargetUpdate {
                    origin: body.origin,
                    collector_node_id: body.collector_node_id,
                    credential: body.credential,
                    ca_pem: body.ca_pem,
                    enabled: body.enabled,
                    expected_revision: body.expected_revision,
                },
            )?)
            .map_err(|_| Error::Storage)
        })
        .await?,
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/diagnostics/target",params(("org"=Uuid,Path)),responses((status=200,body=Value),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn target(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let store = state.store.clone();
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            store.require_server_owner(org, &actor)?;
            serde_json::to_value(db.diagnostic_target(&actor)?).map_err(|_| Error::Storage)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/diagnostics/ingest",request_body=DiagnosticBatch,responses((status=200,body=DiagnosticReceipt),(status=400),(status=401)),security(("bearer"=[])))]
pub(super) async fn ingest(
    State(state): State<ApiState>,
    headers: HeaderMap,
    body: Result<Json<DiagnosticBatch>, JsonRejection>,
) -> Result<Json<DiagnosticReceipt>, ApiError> {
    let Json(batch) = body.map_err(|_| Error::InvalidInput)?;
    let token = bearer(&headers)?;
    let reservation = state.store.api_operation()?;
    let permit = INGEST_SLOTS.try_acquire().map_err(|_| Error::RateLimited)?;
    Ok(Json(
        tokio::task::spawn_blocking(move || {
            let _reservation = reservation;
            let _permit = permit;
            state.store.receive_diagnostics(&token, &batch)
        })
        .await
        .map_err(|_| Error::Storage)??,
    ))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/diagnostics", get(list))
        .route("/v1/orgs/{org}/diagnostics/grants", get(grants).post(issue))
        .route("/v1/orgs/{org}/diagnostics/grants/{grant}", delete(revoke))
        .route(
            "/v1/orgs/{org}/diagnostics/target",
            get(target).put(configure),
        )
        .route("/v1/diagnostics/ingest", post(ingest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope};
    use tower::ServiceExt;
    async fn call(
        app: Router,
        path: String,
        token: Option<&Secret>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut request = Request::builder()
            .uri(path)
            .header("x-request-id", "untrusted-client-secret");
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {}", token.expose()));
        }
        let response = app
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (status, headers, serde_json::from_slice(&body).unwrap())
    }
    #[tokio::test]
    async fn owner_access_and_server_generated_correlation_omit_raw_uris_headers_and_bodies() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Diagnostic fixture",
                "owner",
                &Secret::new("fixture password".into()),
            )
            .unwrap();
        std::fs::write(
            dir.path().join("organization.json"),
            serde_json::to_vec(&org).unwrap(),
        )
        .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let admin = db
            .create_user(
                &owner,
                "admin",
                &Secret::new("fixture admin password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let app = crate::router(store.clone());
        let (status, headers, _) = call(
            app.clone(),
            format!(
                "/v1/orgs/{org}/tasks/{}?secret=private-query-secret",
                Uuid::new_v4()
            ),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let id = headers["x-request-id"].to_str().unwrap();
        assert!(Uuid::parse_str(id).is_ok());
        assert_ne!(id, "untrusted-client-secret");
        let path = format!("/v1/orgs/{org}/diagnostics");
        assert_eq!(
            call(app.clone(), path.clone(), Some(&admin)).await.0,
            StatusCode::FORBIDDEN
        );
        let (status, headers, body) = call(app.clone(), path.clone(), Some(&token)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["cache-control"], "no-store");
        let events = body["events"].as_array().unwrap();
        assert!(events.iter().any(|e| e["event"]["request_id"] == id));
        let text = body.to_string();
        for secret in [
            "private-query-secret",
            "untrusted-client-secret",
            token.expose(),
            admin.expose(),
        ] {
            assert!(!text.contains(secret));
        }
        for query in [
            "?limit=0",
            "?limit=101",
            "?before=-1",
            "?kind=untrusted",
            "?severity=untrusted",
            "?unknown=true",
        ] {
            assert_eq!(
                call(app.clone(), format!("{path}{query}"), Some(&token))
                    .await
                    .0,
                StatusCode::BAD_REQUEST
            );
        }
        let (other, other_token) = store
            .bootstrap(
                "Other",
                "other",
                &Secret::new("fixture other password".into()),
            )
            .unwrap();
        assert_eq!(
            call(
                app,
                format!("/v1/orgs/{other}/diagnostics"),
                Some(&other_token)
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    #[tokio::test]
    async fn caught_panic_returns_redacted_json_and_a_correlated_event() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let app = Router::new()
            .route(
                "/test-panic",
                get(|| async {
                    panic!("synthetic panic detail");
                    #[allow(unreachable_code)]
                    StatusCode::OK
                }),
            )
            .layer(tower_http::catch_panic::CatchPanicLayer::custom(
                panic_response,
            ))
            .layer(axum::middleware::from_fn_with_state(
                (store.clone(), std::sync::Arc::new(ApiMetrics::default())),
                observe,
            ));
        let (status, headers, body) = call(app, "/test-panic".into(), None).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, json!({"error":"storage_error"}));
        let page = store.diagnostics().page(None, 10).unwrap();
        assert_eq!(page.events.len(), 1);
        assert_eq!(
            page.events[0].event.request_id.unwrap().to_string(),
            headers["x-request-id"]
        );
        assert!(
            !serde_json::to_string(&page)
                .unwrap()
                .contains("synthetic panic detail")
        );
        assert!(crate::openapi()["paths"]["/v1/diagnostics/ingest"]["post"].is_object());
    }
}
