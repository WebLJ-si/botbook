//! The bin: agents which were removed can be listed and brought back by an administrator.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::Uuid;
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub(super) struct TrashedAgent {
    id: Uuid,
    name: String,
    removed_at: i64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/trash/agents",params(("org"=Uuid,Path)),responses((status=200,body=Vec<TrashedAgent>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn agents(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<TrashedAgent>>, ApiError> {
    let removed = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.removed_agents(&actor)
    })
    .await?;
    Ok(Json(
        removed
            .into_iter()
            .map(|a| TrashedAgent {
                id: a.id,
                name: a.name,
                removed_at: a.removed_at,
            })
            .collect(),
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/trash/agents/{agent}/restore",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn restore(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.restore_agent(&actor, agent)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/trash/agents", get(agents))
        .route("/v1/orgs/{org}/trash/agents/{agent}/restore", post(restore))
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, http::StatusCode};
    use botbook_core::Secret;
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn an_administrator_lists_and_restores_a_removed_agent() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Bin", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let agent = {
            let mut db = store.open(org).unwrap();
            let owner = db.authenticate(&token).unwrap();
            let lead = db.agents(&owner).unwrap()[0].clone();
            let agent = db
                .create_agent(&owner, "scout", lead.profile_id)
                .unwrap()
                .id;
            db.remove_agent(&owner, agent, "scout").unwrap();
            agent
        };
        let app = crate::router(store);
        let call = |method: &str, path: String, signed_in: bool| {
            let mut request = Request::builder().method(method).uri(path);
            if signed_in {
                request = request.header("authorization", format!("Bearer {}", token.expose()));
            }
            app.clone().oneshot(request.body(Body::empty()).unwrap())
        };
        let list = format!("/v1/orgs/{org}/trash/agents");
        let restore = format!("/v1/orgs/{org}/trash/agents/{agent}/restore");
        assert_eq!(
            call("GET", list.clone(), false).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let listed = call("GET", list.clone(), true).await.unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let body = axum::body::to_bytes(listed.into_body(), 65536)
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&body).contains("scout"));
        assert_eq!(
            call("POST", restore.clone(), false).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call("POST", restore.clone(), true).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            call("POST", restore, true).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        let empty = call("GET", list, true).await.unwrap();
        let body = axum::body::to_bytes(empty.into_body(), 65536)
            .await
            .unwrap();
        assert_eq!(&body[..], b"[]");
    }
}
