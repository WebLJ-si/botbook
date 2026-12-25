//! Organization-wide, metadata-only dashboard invalidations.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Router,
    extract::{Path, State},
    http::HeaderMap,
    response::Sse,
    routing::get,
};
use botbook_core::Uuid;
use std::{convert::Infallible, time::Duration};

pub(super) fn router() -> Router<super::ApiState> {
    Router::new().route("/v1/orgs/{org}/dashboard/events", get(refresh_events))
}

#[utoipa::path(get,path="/v1/orgs/{org}/dashboard/events",params(("org"=Uuid,Path)),responses((status=200,description="Metadata-only dashboard refresh stream",content_type="text/event-stream"),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn refresh_events(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<
    Sse<impl futures_core::Stream<Item = Result<axum::response::sse::Event, Infallible>>>,
    ApiError,
> {
    let token = bearer(&headers)?;
    // Authenticate first so anonymous requests never hold a stream slot.
    let (mut cursor, _) = db(state.store.clone(), org, token.clone(), |db, actor| {
        db.dashboard_refresh_since(&actor, 0)
    })
    .await?;
    let permit = state
        .dashboard_stream_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| botbook_core::Error::RateLimited)?;
    let stream = async_stream::stream! {
        let _permit = permit;
        // Clients receive only a constant invalidation and fetch authorized dashboard data via REST.
        yield Ok(axum::response::sse::Event::default().event("dashboard.refresh").data("{}"));
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let result = db(state.store.clone(), org, token.clone(), move |db, actor| {
                db.dashboard_refresh_since(&actor, cursor)
            }).await;
            match result {
                Ok((latest, changed)) => {
                    cursor = latest;
                    if changed {
                        yield Ok(axum::response::sse::Event::default().event("dashboard.refresh").data("{}"));
                    }
                }
                Err(_) => return,
            }
        }
    };
    Ok(Sse::new(stream).keep_alive(super::KeepAlive::default()))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use botbook_core::Secret;
    use botbook_store::Store;
    use futures_core::Stream;
    use tower::ServiceExt;

    #[tokio::test]
    async fn dashboard_refresh_stream_requires_auth_and_exposes_only_sse() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Dashboard",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut task_store = store.open(org).unwrap();
        let owner = task_store.authenticate(&token).unwrap();
        let sentinel = "private-dashboard-task-content-must-not-leak";
        task_store
            .enqueue(&owner, sentinel, false, false, "dashboard-sentinel")
            .unwrap();
        let app = crate::router(store.clone());
        let path = format!("/v1/orgs/{org}/dashboard/events");
        let missing = app
            .clone()
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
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
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("text/event-stream")
        );
        assert!(!response.headers().contains_key("last-event-id"));
        assert!(crate::openapi()["paths"]["/v1/orgs/{org}/dashboard/events"]["get"].is_object());
        let mut body = std::pin::pin!(response.into_body().into_data_stream());
        let chunk = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            std::future::poll_fn(|cx| body.as_mut().poll_next(cx)),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        let frame = String::from_utf8(chunk.to_vec()).unwrap();
        assert!(frame.contains("event: dashboard.refresh"));
        assert!(frame.contains("data: {}"));
        assert!(!frame.lines().any(|line| line.starts_with("id:")));
        assert!(!frame.contains("task_id") && !frame.contains(sentinel));
        task_store.revoke_token(&owner, owner.token_id).unwrap();
        let ended = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            std::future::poll_fn(|cx| body.as_mut().poll_next(cx)),
        )
        .await
        .expect("stream should close after the next authorization check");
        assert!(ended.is_none());
    }

    #[tokio::test]
    async fn dashboard_refresh_streams_are_bounded_per_process() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Dashboard capacity",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/dashboard/events");
        let request = || {
            Request::builder()
                .uri(&path)
                .header("authorization", format!("Bearer {}", token.expose()))
                .body(Body::empty())
                .unwrap()
        };
        let mut open = Vec::new();
        for _ in 0..64 {
            let response = app.clone().oneshot(request()).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            open.push(response);
        }
        let excess = app.clone().oneshot(request()).await.unwrap();
        assert_eq!(excess.status(), StatusCode::TOO_MANY_REQUESTS);
        drop(open);
        let after_cleanup = app.oneshot(request()).await.unwrap();
        assert_eq!(after_cleanup.status(), StatusCode::OK);
    }
}
