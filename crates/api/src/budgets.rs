//! Observe-only token budget configuration and provider-reported rolling usage.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::HeaderMap,
    routing::get,
};
use botbook_core::{Error, Uuid, budgets::*};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct UpdateBudget {
    limit_tokens: Option<u64>,
    expected_revision: i64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/budgets/organization",params(("org"=Uuid,Path)),responses((status=200,body=TokenBudgetPolicy),(status=401),(status=403)),security(("bearer"=[])))]
async fn organization(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<TokenBudgetPolicy>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.token_budget_policy(&actor, BudgetScope::Organization)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/budgets/organization",params(("org"=Uuid,Path)),request_body=UpdateBudget,responses((status=200,body=TokenBudgetPolicy),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
async fn update_organization(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<UpdateBudget>, JsonRejection>,
) -> Result<Json<TokenBudgetPolicy>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_token_budget_policy(
                &actor,
                BudgetScope::Organization,
                body.limit_tokens,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/budget",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=TokenBudgetPolicy),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn agent(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<TokenBudgetPolicy>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.token_budget_policy(&actor, BudgetScope::Agent(agent))
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/budget",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=UpdateBudget,responses((status=200,body=TokenBudgetPolicy),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
async fn update_agent(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdateBudget>, JsonRejection>,
) -> Result<Json<TokenBudgetPolicy>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_token_budget_policy(
                &actor,
                BudgetScope::Agent(agent),
                body.limit_tokens,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/budgets/organization/usage",params(("org"=Uuid,Path)),responses((status=200,body=SevenDayTokenUsage),(status=401),(status=403)),security(("bearer"=[])))]
async fn organization_usage(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<SevenDayTokenUsage>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.seven_day_token_usage(&actor, BudgetScope::Organization)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/budget/usage",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=SevenDayTokenUsage),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn agent_usage(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<SevenDayTokenUsage>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.seven_day_token_usage(&actor, BudgetScope::Agent(agent))
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/budgets/organization",
            get(organization).put(update_organization),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/budget",
            get(agent).put(update_agent),
        )
        .route(
            "/v1/orgs/{org}/budgets/organization/usage",
            get(organization_usage),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/budget/usage",
            get(agent_usage),
        )
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use botbook_core::{DriverKind, Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    #[tokio::test]
    async fn organization_budget_is_admin_only_revisioned_and_observe_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap(
                "Fixture",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let reader_token = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let profile = db
            .create_profile(&owner, "budget-fixture", DriverKind::CodexCli, false)
            .unwrap();
        let agent = db.create_agent(&owner, "budget-agent", profile.id).unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/budgets/organization");
        let call = |method: &'static str, token: &str, body: Option<Value>| {
            let mut request = Request::builder()
                .method(method)
                .uri(&path)
                .header("authorization", format!("Bearer {}", token));
            let body = if let Some(value) = body {
                request = request.header("content-type", "application/json");
                Body::from(value.to_string())
            } else {
                Body::empty()
            };
            request.body(body).unwrap()
        };
        let response = app
            .clone()
            .oneshot(call("GET", owner_token.expose(), None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let initial: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 8192)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(initial["revision"], 0);
        assert_eq!(initial["mode"], "observe_only");
        assert_eq!(initial["limit_tokens"], Value::Null);

        let response = app
            .clone()
            .oneshot(call(
                "PUT",
                owner_token.expose(),
                Some(json!({"limit_tokens":1000,"expected_revision":0})),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let saved: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 8192)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(saved["revision"], 1);
        assert_eq!(saved["mode"], "observe_only");
        assert_eq!(saved["limit_tokens"], 1000);

        let response = app
            .clone()
            .oneshot(call(
                "PUT",
                owner_token.expose(),
                Some(json!({"limit_tokens":2000,"expected_revision":0})),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let response = app
            .clone()
            .oneshot(call(
                "PUT",
                reader_token.expose(),
                Some(json!({"limit_tokens":2000,"expected_revision":1})),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let agent_path = format!("/v1/orgs/{org}/agents/{}/budget", agent.id);
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&agent_path)
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let agent_policy: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 8192)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(agent_policy["scope"]["kind"], "agent");
        assert_eq!(agent_policy["scope"]["agent_id"], agent.id.to_string());
        let agent_usage_path = format!("{agent_path}/usage");
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&agent_usage_path)
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            crate::openapi()["paths"]["/v1/orgs/{org}/agents/{agent}/budget"]["get"].is_object()
        );
        let response = app
            .clone()
            .oneshot(call("GET", reader_token.expose(), None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(
            crate::openapi()["paths"]["/v1/orgs/{org}/budgets/organization"]["put"].is_object()
        );
    }
}
