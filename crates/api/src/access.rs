//! Admin routes for who may use which agent and account, and how much.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::{Error, Uuid, access::*};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AgentAccountRules {
    rules: Vec<AccountRule>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/access",params(("org"=Uuid,Path)),responses((status=200,body=AccessOverview),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn overview(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<AccessOverview>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.access_overview(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/access-rules",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=AgentAccountRules,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set_agent(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<AgentAccountRules>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        actor.admin()?;
        percent_can_be_read(body.rules.iter().any(|r| r.max_account_percent.is_some()))?;
        db.set_agent_account_rules(&actor, agent, &body.rules)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put,path="/v1/orgs/{org}/users/{user}/access-rule",params(("org"=Uuid,Path),("user"=Uuid,Path)),request_body=UserRule,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set_user(
    State(state): State<ApiState>,
    Path((org, user)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UserRule>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        actor.admin()?;
        percent_can_be_read(body.max_account_percent.is_some())?;
        db.set_user_rule(&actor, user, &body)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Account percents are read only through the Kubernetes pod runtime. Elsewhere a percent limit
/// would hold work back for good, so it is refused.
fn percent_can_be_read(requested: bool) -> botbook_core::Result<()> {
    if requested && !botbook_drivers::k3s_cli_sandbox::is_available() {
        Err(Error::SandboxUnavailable)
    } else {
        Ok(())
    }
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/access", get(overview))
        .route("/v1/orgs/{org}/agents/{agent}/access-rules", put(set_agent))
        .route("/v1/orgs/{org}/users/{user}/access-rule", put(set_user))
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, http::StatusCode};
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn access_rules_require_an_admin_and_are_audited() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Access", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member = db
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let ana = db.authenticate(&member).unwrap().user_id;
        let profile = db
            .create_profile(&owner, "mock", botbook_core::DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&owner, "agent", profile.id).unwrap().id;
        let app = crate::router(store);
        assert!(crate::openapi()["paths"]["/v1/orgs/{org}/access"]["get"].is_object());
        let calls = [
            (
                "GET",
                format!("/v1/orgs/{org}/access"),
                String::new(),
                StatusCode::OK,
            ),
            (
                "PUT",
                format!("/v1/orgs/{org}/agents/{agent}/access-rules"),
                format!(
                    r#"{{"rules":[{{"profile_id":"{}","allowed":false,"weekly_tokens":null,"max_account_percent":null}}]}}"#,
                    profile.id
                ),
                StatusCode::NO_CONTENT,
            ),
            (
                "PUT",
                format!("/v1/orgs/{org}/users/{ana}/access-rule"),
                r#"{"all_agents":false,"agent_ids":[],"weekly_tokens":1000}"#.to_owned(),
                StatusCode::NO_CONTENT,
            ),
            // No pod runtime here, so no percent could ever be read.
            (
                "PUT",
                format!("/v1/orgs/{org}/users/{ana}/access-rule"),
                r#"{"all_agents":true,"agent_ids":[],"weekly_tokens":null,"max_account_percent":50}"#
                    .to_owned(),
                StatusCode::SERVICE_UNAVAILABLE,
            ),
        ];
        for (method, path, body, expected) in calls {
            let call = |token: Option<&str>| {
                let mut request = Request::builder()
                    .method(method)
                    .uri(&path)
                    .header("content-type", "application/json");
                if let Some(token) = token {
                    request = request.header("authorization", format!("Bearer {token}"));
                }
                app.clone()
                    .oneshot(request.body(Body::from(body.clone())).unwrap())
            };
            assert_eq!(call(None).await.unwrap().status(), StatusCode::UNAUTHORIZED);
            assert_eq!(
                call(Some(member.expose())).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
            let before = db.verify_audit().unwrap();
            assert_eq!(call(Some(token.expose())).await.unwrap().status(), expected);
            assert_eq!(
                db.verify_audit().unwrap() > before,
                expected == StatusCode::NO_CONTENT
            );
        }
    }
}
