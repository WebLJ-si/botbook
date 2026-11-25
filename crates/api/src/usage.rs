//! Administrator-only, paginated execution observations; no prompts, credentials or estimates.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::HeaderMap,
    routing::get,
};
use botbook_core::{
    Error, Uuid, budgets::WeeklyUsagePlanner, inefficiency::InefficiencyReport, usage::UsagePage,
};
use serde::Deserialize;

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
                assert!(!serialized.contains("private repeated input"));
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
}
