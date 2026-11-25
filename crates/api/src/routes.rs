use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::HeaderMap,
    routing::get,
};
use botbook_core::routing::AgentRouteConfig;
use botbook_core::{Error, Uuid};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdateRoute(AgentRouteConfig);

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/route",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=AgentRouteConfig),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn read(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<AgentRouteConfig>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.agent_route(&actor, agent)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/route",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=AgentRouteConfig,responses((status=200,body=AgentRouteConfig),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn update(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdateRoute>, JsonRejection>,
) -> Result<Json<AgentRouteConfig>, ApiError> {
    let Json(UpdateRoute(config)) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_agent_route_selection(
                &actor,
                agent,
                config.links,
                config.policy,
                config.selection,
                config.revision,
            )
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route("/v1/orgs/{org}/agents/{agent}/route", get(read).put(update))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn route_settings_require_admin_and_use_optimistic_revision() {
        assert!(
            crate::openapi()["paths"]
                .get("/v1/orgs/{org}/agents/{agent}/route")
                .is_some()
        );
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap("Test", "owner", &Secret::new("owner password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let agent = db.agents(&owner).unwrap()[0].id;
        let reader = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/agents/{agent}/route");
        let request = |method: &str, token: Option<&Secret>, body: Option<String>| {
            let mut request = Request::builder().method(method).uri(&path);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {}", token.expose()));
            }
            let mut request = request.header("x-organization-id", org.to_string());
            if body.is_some() {
                request = request.header("content-type", "application/json");
            }
            request
                .body(body.map(Body::from).unwrap_or_else(Body::empty))
                .unwrap()
        };
        assert_eq!(
            app.clone()
                .oneshot(request("GET", None, None))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            app.clone()
                .oneshot(request("GET", Some(&reader), None))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let body = serde_json::json!({"links":[],"policy":{"availability":"only_available","api_key_opt_in":null},"selection":"least_used","revision":0}).to_string();
        assert_eq!(
            app.clone()
                .oneshot(request("PUT", Some(&reader), Some(body.clone())))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.clone()
                .oneshot(request("PUT", Some(&owner_token), Some(body.clone())))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            app.clone()
                .oneshot(request("PUT", Some(&owner_token), Some(body)))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let unknown = serde_json::json!({"links":[],"policy":{"availability":"only_available","api_key_opt_in":null},"revision":1,"unexpected":true}).to_string();
        assert_eq!(
            app.clone()
                .oneshot(request("PUT", Some(&owner_token), Some(unknown)))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let response = app
            .clone()
            .oneshot(request("GET", Some(&owner_token), None))
            .await
            .unwrap();
        let value: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(value["revision"], 1);
        assert_eq!(value["selection"], "least_used");
        let cost_aware = serde_json::json!({
            "links": [],
            "policy": {"availability": "only_available", "api_key_opt_in": null},
            "selection": "cost_aware",
            "revision": 1
        })
        .to_string();
        let response = app
            .oneshot(request("PUT", Some(&owner_token), Some(cost_aware)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(value["selection"], "cost_aware");
    }
}
