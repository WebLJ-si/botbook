//! Administrative decisions for tasks awaiting execution approval.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use botbook_core::Uuid;

#[utoipa::path(post,path="/v1/orgs/{org}/tasks/{task}/reject",params(("org"=Uuid,Path),("task"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn reject(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.reject_task(&actor, task)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route("/v1/orgs/{org}/tasks/{task}/reject", post(reject))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn rejection_route_enforces_authority_and_reports_terminal_conflict() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap("Test", "owner", &Secret::new("test owner password".into()))
            .unwrap();
        let mut database = store.open(org).unwrap();
        let owner = database.authenticate(&owner_token).unwrap();
        let reader = database
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader test password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let pending = database
            .enqueue(&owner, "needs review", false, true, "review")
            .unwrap();
        let path = format!("/v1/orgs/{org}/tasks/{}/reject", pending.id);
        let request = |token: Option<&Secret>| {
            let mut request = Request::builder().method("POST").uri(&path);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {}", token.expose()));
            }
            request.body(Body::empty()).unwrap()
        };
        let app = crate::router(store);
        assert_eq!(
            app.clone().oneshot(request(None)).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            app.clone()
                .oneshot(request(Some(&reader)))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.clone()
                .oneshot(request(Some(&owner_token)))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            app.oneshot(request(Some(&owner_token)))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let task = database.task(&owner, pending.id).unwrap();
        assert_eq!(task.state, "failed");
        assert_eq!(task.error.as_deref(), Some("approval_rejected"));
        assert!(database.verify_audit().is_ok());
    }
}
