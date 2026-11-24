//! Authenticated queue/history discovery with bounded, strict query parameters.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::HeaderMap,
};
use botbook_core::{
    Error, Uuid,
    task_list::{TaskPage, TaskStateFilter},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    before: Option<i64>,
    state: Option<TaskStateFilter>,
    limit: Option<u16>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/tasks",params(("org"=Uuid,Path),("before"=Option<i64>,Query),("state"=Option<TaskStateFilter>,Query),("limit"=Option<u16>,Query)),responses((status=200,body=TaskPage),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<TaskPage>, ApiError> {
    let Query(query) = query.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.list_tasks(&actor, query.before, query.state, query.limit.unwrap_or(50))
        })
        .await?,
    ))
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
    async fn list_requires_auth_and_valid_queries_and_guests_receive_only_shared_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Listing",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let guest = db
            .create_user(
                &owner,
                "guest",
                &Secret::new("fixture guest password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let public = db
            .enqueue(&owner, "private listing content", true, false, "public")
            .unwrap();
        db.enqueue(&owner, "hidden from guest", false, true, "private")
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/tasks");
        let missing = app
            .clone()
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
        for (credential, count) in [(&token, 2), (&guest, 1)] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(&path)
                        .header("authorization", format!("Bearer {}", credential.expose()))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = to_bytes(response.into_body(), 32768).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["tasks"].as_array().unwrap().len(), count);
            assert!(
                !String::from_utf8(bytes.to_vec())
                    .unwrap()
                    .contains("private listing content")
            );
            if count == 1 {
                assert_eq!(body["tasks"][0]["id"], public.id.to_string());
            }
        }
        for query in [
            "?limit=0",
            "?limit=101",
            "?before=-1",
            "?state=unknown",
            "?unsupported=true",
        ] {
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
        assert!(crate::openapi()["paths"]["/v1/orgs/{org}/tasks"]["get"].is_object());
    }
}
