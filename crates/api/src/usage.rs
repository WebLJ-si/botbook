//! Administrator-only, paginated execution observations; no prompts, credentials or estimates.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::{Path, Query, State, rejection::QueryRejection},
    http::Request,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use botbook_core::{
    Error, Uuid,
    budgets::WeeklyUsagePlanner,
    inefficiency::InefficiencyReport,
    usage::{ProfileTokenPricing, TokenPriceRates, UsagePage},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const MAX_ARTIFACT_BYTES: usize = botbook_store::artifacts::MAX_ARTIFACT_BYTES;

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetProfileTokenPricing {
    expected_revision: i64,
    rates: TokenPriceRates,
}

#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/pricing",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=200,body=ProfileTokenPricing),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn pricing(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<ProfileTokenPricing>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.profile_token_pricing(&actor, profile)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/profiles/{profile}/pricing",params(("org"=Uuid,Path),("profile"=Uuid,Path)),request_body=SetProfileTokenPricing,responses((status=200,body=ProfileTokenPricing),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn set_pricing(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetProfileTokenPricing>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ProfileTokenPricing>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_profile_token_pricing(&actor, profile, body.rates, body.expected_revision)
        })
        .await?,
    ))
}

#[derive(serde::Serialize, ToSchema)]
pub(super) struct ArtifactUpload {
    sha256: String,
    size_bytes: u64,
}

#[utoipa::path(post,path="/v1/orgs/{org}/artifacts",params(("org"=Uuid,Path)),request_body(content=Vec<u8>,content_type="application/octet-stream"),responses((status=201,body=ArtifactUpload),(status=400),(status=401),(status=403),(status=413)),security(("bearer"=[])))]
pub(super) async fn upload_artifact(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    request: Request<Body>,
) -> Result<Response, ApiError> {
    let headers = request.headers();
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::trim);
    if content_type != Some("application/octet-stream") {
        return Err(Error::InvalidInput.into());
    }
    let token = bearer(headers)?;
    db(state.store.clone(), org, token.clone(), |_, actor| {
        actor.admin()
    })
    .await?;
    if headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > MAX_ARTIFACT_BYTES as u64)
    {
        let mut response = StatusCode::PAYLOAD_TOO_LARGE.into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return Ok(response);
    }
    let bytes = match to_bytes(request.into_body(), MAX_ARTIFACT_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            let mut response = StatusCode::PAYLOAD_TOO_LARGE.into_response();
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            return Ok(response);
        }
    };
    let artifact = db(state.store, org, token, move |db, actor| {
        db.put_artifact(&actor, &bytes)
    })
    .await?;
    let mut response = (
        StatusCode::CREATED,
        Json(ArtifactUpload {
            sha256: artifact.sha256,
            size_bytes: artifact.size_bytes,
        }),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

#[utoipa::path(get,path="/v1/orgs/{org}/artifacts/{sha256}",params(("org"=Uuid,Path), ("sha256"=String,Path)),responses((status=200,description="Artifact bytes",content_type="application/octet-stream",body=Vec<u8>),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn download_artifact(
    State(state): State<ApiState>,
    Path((org, sha256)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let bytes = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.read_artifact(&actor, &sha256)
    })
    .await?;
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Page {
    before: Option<i64>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/usage",params(("org"=Uuid,Path),("profile"=Uuid,Path),("before"=Option<i64>,Query)),responses((status=200,body=UsagePage),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn profile(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    page: Result<Query<Page>, QueryRejection>,
) -> Result<Json<UsagePage>, ApiError> {
    let Query(page) = page.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.profile_usage(&actor, profile, page.before)
        })
        .await?,
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/usage",params(("org"=Uuid,Path),("agent"=Uuid,Path),("before"=Option<i64>,Query)),responses((status=200,body=UsagePage),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn agent(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    page: Result<Query<Page>, QueryRejection>,
) -> Result<Json<UsagePage>, ApiError> {
    let Query(page) = page.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.agent_usage(&actor, agent, page.before)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/usage/planner",params(("org"=Uuid,Path)),responses((status=200,body=WeeklyUsagePlanner),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn planner(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<WeeklyUsagePlanner>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.weekly_usage_planner(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/inefficiency",params(("org"=Uuid,Path)),responses((status=200,body=InefficiencyReport),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn inefficiency(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<InefficiencyReport>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.inefficiency_report(&actor)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/artifacts", post(upload_artifact))
        .route("/v1/orgs/{org}/artifacts/{sha256}", get(download_artifact))
        .route(
            "/v1/orgs/{org}/profiles/{profile}/pricing",
            get(pricing).put(set_pricing),
        )
        .route("/v1/orgs/{org}/profiles/{profile}/usage", get(profile))
        .route("/v1/orgs/{org}/agents/{agent}/usage", get(agent))
        .route("/v1/orgs/{org}/usage/planner", get(planner))
        .route("/v1/orgs/{org}/inefficiency", get(inefficiency))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn profile_pricing_api_is_admin_only_and_uses_revisioned_decimal_rates() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Fixture",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(
                &owner,
                "price-api",
                botbook_core::DriverKind::CodexCli,
                false,
            )
            .unwrap();
        let reader = db
            .create_user(
                &owner,
                "price-api-reader",
                &Secret::new("price api reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        drop(db);

        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/profiles/{}/pricing", profile.id);
        let body = serde_json::json!({
            "expected_revision": 0,
            "rates": {
                "input_eur_per_million": "0.15",
                "cached_input_eur_per_million": "0.075",
                "output_eur_per_million": "0.60"
            }
        });
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", reader.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let result: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 2048).await.unwrap()).unwrap();
        assert_eq!(result["revision"], 1);
        assert_eq!(result["rates"]["input_eur_per_million"], "0.150000");

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);

        let response = app
            .oneshot(
                Request::builder()
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn usage_routes_require_admin_and_expose_observations_without_conversation_content() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Fixture",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let reader = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let task = db
            .enqueue(
                &owner,
                "private usage fixture content",
                false,
                false,
                "usage",
            )
            .unwrap();
        db.claim().unwrap().unwrap();
        db.complete(task.id, "private answer").unwrap();
        let app = crate::router(store);
        for suffix in [
            format!("agents/{}/usage", task.agent_id),
            format!("profiles/{}/usage", task.profile_id),
        ] {
            let path = format!("/v1/orgs/{org}/{suffix}");
            for (credential, status) in [
                (None, StatusCode::UNAUTHORIZED),
                (Some(&reader), StatusCode::FORBIDDEN),
                (Some(&token), StatusCode::OK),
            ] {
                let mut request = Request::builder().uri(&path);
                if let Some(credential) = credential {
                    request =
                        request.header("authorization", format!("Bearer {}", credential.expose()));
                }
                let response = app
                    .clone()
                    .oneshot(request.body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                assert_eq!(response.status(), status);
                if status == StatusCode::OK {
                    let bytes = to_bytes(response.into_body(), 32768).await.unwrap();
                    let page: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(page["attempts"].as_array().unwrap().len(), 1);
                    let attempt = &page["attempts"][0];
                    assert_eq!(attempt["state"], "completed");
                    assert_eq!(attempt["measurement"], "not_applicable");
                    assert!(
                        attempt["tokens"].is_null()
                            && attempt["quota_percent"].is_null()
                            && attempt["cost_eur"].is_null()
                    );
                    assert!(
                        !String::from_utf8(bytes.to_vec())
                            .unwrap()
                            .contains("private")
                    );
                }
            }
            for query in ["?before=0", "?before=invalid", "?extra=true"] {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .uri(format!("{path}{query}"))
                            .header("authorization", format!("Bearer {}", token.expose()))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            }
        }
        let document = crate::openapi();
        assert!(document["paths"]["/v1/orgs/{org}/agents/{agent}/usage"]["get"].is_object());
    }

    #[tokio::test]
    async fn weekly_planner_is_admin_only_and_keeps_unmeasured_values_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Planner fixture",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let reader = db
            .create_user(
                &owner,
                "planner-reader",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        db.set_token_budget_policy(
            &owner,
            botbook_core::BudgetScope::Organization,
            Some(100),
            0,
        )
        .unwrap();
        drop(db);

        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/usage/planner");
        for (credential, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(&reader), StatusCode::FORBIDDEN),
            (Some(&token), StatusCode::OK),
        ] {
            let mut request = Request::builder().uri(&path);
            if let Some(credential) = credential {
                request =
                    request.header("authorization", format!("Bearer {}", credential.expose()));
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            if expected == StatusCode::OK {
                let body = to_bytes(response.into_body(), 32768).await.unwrap();
                let value: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(value["organization_limit_tokens"], 100);
                assert!(value["organization_window"]["observed_tokens"].is_null());
                assert!(value["configured_threshold_remaining_tokens"].is_null());
                assert!(value["suggestion"].is_null());
                assert!(value["provider_quota_remaining"].is_null());
                assert!(value["quota_percent"].is_null());
                assert!(value["cost_eur"].is_null());
                assert!(value["projected_need_tokens"].is_null());
            }
        }
        assert!(crate::openapi()["paths"]["/v1/orgs/{org}/usage/planner"]["get"].is_object());
    }

    #[tokio::test]
    async fn inefficiency_report_is_admin_only_and_never_exposes_task_content() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Detector fixture",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let reader = db
            .create_user(
                &owner,
                "detector-reader",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        db.enqueue(&owner, "private repeated input", false, false, "detector")
            .unwrap();
        db.enqueue(
            &owner,
            " PRIVATE   repeated input ",
            false,
            false,
            "detector-2",
        )
        .unwrap();
        drop(db);

        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/inefficiency");
        for (credential, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(&reader), StatusCode::FORBIDDEN),
            (Some(&token), StatusCode::OK),
        ] {
            let mut request = Request::builder().uri(&path);
            if let Some(credential) = credential {
                request =
                    request.header("authorization", format!("Bearer {}", credential.expose()));
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            if expected == StatusCode::OK {
                let body = to_bytes(response.into_body(), 32768).await.unwrap();
                let json: Value = serde_json::from_slice(&body).unwrap();
                let serialized = json.to_string();
                assert_eq!(json["oversized_inputs_skipped"], 0);
                assert!(!serialized.contains("private repeated input"));
                assert_eq!(json["usage_outcomes"]["sampled_recent_tasks"], 2);
                assert_eq!(json["usage_outcomes"]["sampled_completed_tasks"], 0);
                assert_eq!(
                    json["usage_outcomes"]["tasks_with_complete_provider_usage"],
                    0
                );
                assert_eq!(json["usage_outcomes"]["agents"], serde_json::json!([]));
                assert!(
                    json["signals"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|signal| signal["kind"] == "repeated_input" && signal["count"] == 2)
                );
            }
        }
        assert!(crate::openapi()["paths"]["/v1/orgs/{org}/inefficiency"]["get"].is_object());
    }

    #[tokio::test]
    async fn artifact_upload_and_download_are_admin_only_bounded_and_content_addressed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Artifact fixture",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let reader = db
            .create_user(
                &owner,
                "artifact-reader",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        drop(db);

        let app = crate::router(store);
        let upload_path = format!("/v1/orgs/{org}/artifacts");
        let payload = b"opaque artifact bytes";
        let upload = |credential: Option<&botbook_core::Secret>, content_type: &str, body: Body| {
            let mut request = Request::builder()
                .method("POST")
                .uri(&upload_path)
                .header("content-type", content_type);
            if let Some(credential) = credential {
                request =
                    request.header("authorization", format!("Bearer {}", credential.expose()));
            }
            request.body(body).unwrap()
        };

        assert_eq!(
            app.clone()
                .oneshot(upload(
                    None,
                    "application/octet-stream",
                    Body::from(payload.to_vec())
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            app.clone()
                .oneshot(upload(
                    Some(&reader),
                    "application/octet-stream",
                    Body::from(payload.to_vec())
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.clone()
                .oneshot(upload(
                    Some(&token),
                    "application/json",
                    Body::from(payload.to_vec())
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let uploaded = app
            .clone()
            .oneshot(upload(
                Some(&token),
                "application/octet-stream",
                Body::from(payload.to_vec()),
            ))
            .await
            .unwrap();
        assert_eq!(uploaded.status(), StatusCode::CREATED);
        assert_eq!(uploaded.headers()["cache-control"], "no-store");
        let result: Value =
            serde_json::from_slice(&to_bytes(uploaded.into_body(), 1024).await.unwrap()).unwrap();
        let sha256 = result["sha256"].as_str().unwrap();
        assert_eq!(
            sha256,
            "aea061691c929aaf89900589ec812b9eaf46d685685dbe013fe1796fba8163b8"
        );
        assert_eq!(result["size_bytes"], payload.len());

        let download_path = format!("{upload_path}/{sha256}");
        for (credential, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(&reader), StatusCode::FORBIDDEN),
            (Some(&token), StatusCode::OK),
        ] {
            let mut request = Request::builder().uri(&download_path);
            if let Some(credential) = credential {
                request =
                    request.header("authorization", format!("Bearer {}", credential.expose()));
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            if expected == StatusCode::OK {
                assert_eq!(
                    response.headers()["content-type"],
                    "application/octet-stream"
                );
                assert_eq!(response.headers()["cache-control"], "no-store");
                assert_eq!(
                    to_bytes(response.into_body(), 1024).await.unwrap().as_ref(),
                    payload
                );
            }
        }

        let too_large = vec![0; botbook_store::artifacts::MAX_ARTIFACT_BYTES + 1];
        let response = app
            .oneshot(upload(
                Some(&token),
                "application/octet-stream",
                Body::from(too_large),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
