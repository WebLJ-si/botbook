//! Optional per-agent custom React dashboard storage under DATA_DIR.
//! Dashboards are treated as untrusted data by the server and rendered only inside a null-origin
//! sandboxed iframe on the client.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use botbook_core::{Error, Uuid};
use botbook_store::ui_documents::UiDocument;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const MAX_DASHBOARD_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentDashboardDoc {
    pub title: String,
    pub enabled: bool,
    pub code: String,
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/dashboard",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=AgentDashboardDoc),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn read(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<AgentDashboardDoc>, ApiError> {
    let doc = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.ui_document::<AgentDashboardDoc>(&actor, UiDocument::AgentDashboard(agent))
    })
    .await?;
    Ok(Json(doc))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/dashboard",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=AgentDashboardDoc,responses((status=200,body=AgentDashboardDoc),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn write(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<AgentDashboardDoc>, JsonRejection>,
) -> Result<(StatusCode, Json<AgentDashboardDoc>), ApiError> {
    let Json(doc) = body.map_err(|_| Error::InvalidInput)?;
    if doc.title.len() > 120 || doc.code.len() > MAX_DASHBOARD_BYTES {
        return Err(Error::InvalidInput.into());
    }
    let saved = doc.clone();
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(
            &actor,
            UiDocument::AgentDashboard(agent),
            |value: &mut AgentDashboardDoc| {
                *value = saved;
                Ok(())
            },
        )
    })
    .await?;
    Ok((StatusCode::OK, Json(doc)))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/agents/{agent}/dashboard",
            get(read).put(write),
        )
        // Escaped JSON is larger than the 64 KiB of code it carries; the global 40 KiB cap is too small.
        .layer(DefaultBodyLimit::max(512 * 1024))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::Secret;
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    #[tokio::test]
    async fn custom_agent_dashboard_round_trips_and_requires_auth() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "DashOrg",
                "owner",
                &Secret::new("dash test password".into()),
            )
            .unwrap();
        let db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let agent = db.agents(&owner).unwrap().into_iter().next().unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/agents/{}/dashboard", agent.id);

        let unauth = app
            .clone()
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        let put = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "title": "Coder React Board",
                            "enabled": true,
                            "code": "function App({ data }) { return React.createElement('h2', null, data.agent.name); }"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(put.status(), StatusCode::OK);

        let get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_slice(&to_bytes(get.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert_eq!(body["title"], "Coder React Board");
        assert_eq!(body["enabled"], true);

        let big = app
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"title":"Big","enabled":true,"code":"x".repeat(60 * 1024)})
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(big.status(), StatusCode::OK);
    }
}
