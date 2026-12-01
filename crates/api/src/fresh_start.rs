//! The owner's fresh start: agents, AI accounts and their work are deleted after a backup.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::HeaderMap,
    routing::post,
};
use botbook_core::{Error, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct FreshStart {
    /// The organization's exact name, typed again.
    confirm_name: String,
}

#[derive(Serialize, ToSchema)]
pub(super) struct FreshStartDone {
    backup: String,
    removed_agents: u64,
    removed_profiles: u64,
    folders_left: u64,
}

#[utoipa::path(post,path="/v1/orgs/{org}/fresh-start",params(("org"=Uuid,Path)),request_body=FreshStart,responses((status=200,body=FreshStartDone),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn fresh_start(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<FreshStart>, JsonRejection>,
) -> Result<Json<FreshStartDone>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let report = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.fresh_start(&actor, &body.confirm_name)
    })
    .await?;
    Ok(Json(FreshStartDone {
        backup: report.backup,
        removed_agents: report.removed_agents,
        removed_profiles: report.removed_profiles,
        folders_left: report.folders_left,
    }))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route("/v1/orgs/{org}/fresh-start", post(fresh_start))
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, http::StatusCode};
    use botbook_core::Secret;
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn needs_a_signed_in_owner_and_the_organization_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Fresh", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let app = crate::router(store);
        let call = |name: &str, signed_in: bool| {
            let mut request = Request::post(format!("/v1/orgs/{org}/fresh-start"))
                .header("content-type", "application/json");
            if signed_in {
                request = request.header("authorization", format!("Bearer {}", token.expose()));
            }
            let body = format!("{{\"confirm_name\":\"{name}\"}}");
            app.clone().oneshot(request.body(Body::from(body)).unwrap())
        };
        for (name, signed_in, status) in [
            ("Fresh", false, StatusCode::UNAUTHORIZED),
            ("fresh", true, StatusCode::BAD_REQUEST),
            ("Fresh", true, StatusCode::OK),
        ] {
            assert_eq!(call(name, signed_in).await.unwrap().status(), status);
        }
    }
}
