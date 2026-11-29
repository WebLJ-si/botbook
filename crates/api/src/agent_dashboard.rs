//! Optional per-agent custom React dashboard storage under DATA_DIR.
//! Dashboards are treated as untrusted data by the server and rendered only inside a null-origin
//! sandboxed iframe on the client.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use botbook_core::{Error, Uuid};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use utoipa::ToSchema;

const MAX_DASHBOARD_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentDashboardDoc {
    pub title: String,
    pub enabled: bool,
    pub code: String,
}

fn dashboard_path(root: &std::path::Path, org: Uuid, agent: Uuid) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join("agent_dashboards")
        .join(format!("{agent}.json"))
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/dashboard",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=AgentDashboardDoc),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn read(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<AgentDashboardDoc>, ApiError> {
    let store = state.store.clone();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    let path = dashboard_path(store.root(), org, agent);
    let doc = tokio::task::spawn_blocking(move || -> botbook_core::Result<AgentDashboardDoc> {
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(AgentDashboardDoc {
                title: String::new(),
                enabled: false,
                code: String::new(),
            }),
            Err(_) => Err(Error::Storage),
        }
    })
    .await
    .map_err(|_| Error::Storage)??;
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
    let store = state.store.clone();
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_agent_dashboard_update(&actor, agent)
    })
    .await?;
    let bytes = serde_json::to_vec(&doc).map_err(|_| Error::Storage)?;
    let path = dashboard_path(store.root(), org, agent);
    tokio::task::spawn_blocking(move || -> botbook_core::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|_| Error::Storage)?;
        }
        std::fs::write(&path, bytes).map_err(|_| Error::Storage)?;
        Ok(())
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok((StatusCode::OK, Json(doc)))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route(
        "/v1/orgs/{org}/agents/{agent}/dashboard",
        get(read).put(write),
    )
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
    }
}
