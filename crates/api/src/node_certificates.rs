//! Admin-only CRUD for node certificate fingerprint pins; no TLS transport is implemented.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{post, put},
};
use botbook_core::{Error, Uuid, node_certificates::ApprovedNodeCertificate};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EnrollNodeCertificate {
    node_id: Uuid,
    sha256_fingerprint: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateNodeCertificate {
    sha256_fingerprint: String,
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RevokeNodeCertificate {
    expected_revision: i64,
}

#[utoipa::path(post,path="/v1/orgs/{org}/node-certificates",params(("org"=Uuid,Path)),request_body=EnrollNodeCertificate,responses((status=201,body=ApprovedNodeCertificate),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
async fn enroll(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<EnrollNodeCertificate>, JsonRejection>,
) -> Result<(StatusCode, Json<ApprovedNodeCertificate>), ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    let value = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.enroll_node_certificate(&actor, body.node_id, &body.sha256_fingerprint)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(value)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/node-certificates/{node}",params(("org"=Uuid,Path),("node"=Uuid,Path)),request_body=RotateNodeCertificate,responses((status=200,body=ApprovedNodeCertificate),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
async fn rotate(
    State(state): State<ApiState>,
    Path((org, node)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RotateNodeCertificate>, JsonRejection>,
) -> Result<Json<ApprovedNodeCertificate>, ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.rotate_node_certificate(
                &actor,
                node,
                &body.sha256_fingerprint,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/node-certificates/{node}/revoke",params(("org"=Uuid,Path),("node"=Uuid,Path)),request_body=RevokeNodeCertificate,responses((status=200,body=ApprovedNodeCertificate),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
async fn revoke(
    State(state): State<ApiState>,
    Path((org, node)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RevokeNodeCertificate>, JsonRejection>,
) -> Result<Json<ApprovedNodeCertificate>, ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.revoke_node_certificate(&actor, node, body.expected_revision)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/node-certificates", post(enroll))
        .route("/v1/orgs/{org}/node-certificates/{node}", put(rotate))
        .route(
            "/v1/orgs/{org}/node-certificates/{node}/revoke",
            post(revoke),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::json;
    use tower::ServiceExt;

    #[tokio::test]
    async fn node_certificate_routes_are_admin_only_revisioned_and_audited() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap(
                "Test",
                "owner",
                &Secret::new("synthetic owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let admin_token = db
            .create_user(
                &owner,
                "admin",
                &Secret::new("synthetic admin password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let member = db
            .create_user(
                &owner,
                "member",
                &Secret::new("synthetic member password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let reader = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("synthetic reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let app = crate::router(store.clone());
        let node = Uuid::new_v4();
        let root = format!("/v1/orgs/{org}/node-certificates");
        let send = |token: &Secret, method: &'static str, path: String, body: serde_json::Value| {
            let token = token.expose().to_owned();
            let app = app.clone();
            async move {
                let response = app
                    .oneshot(
                        Request::builder()
                            .method(method)
                            .uri(path)
                            .header("authorization", format!("Bearer {token}"))
                            .header("content-type", "application/json")
                            .body(Body::from(body.to_string()))
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                let status = response.status();
                let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
                (
                    status,
                    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
                )
            }
        };
        let fp_a = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let fp_b = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        assert_eq!(
            send(
                &member,
                "POST",
                root.clone(),
                json!({"node_id":node,"sha256_fingerprint":fp_a})
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(
                &reader,
                "POST",
                root.clone(),
                json!({"node_id":node,"sha256_fingerprint":fp_a})
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, enrolled) = send(
            &admin_token,
            "POST",
            root.clone(),
            json!({"node_id":node,"sha256_fingerprint":fp_a}),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(enrolled["organization_id"], org.to_string());
        assert_eq!(enrolled["node_id"], node.to_string());
        assert_eq!(enrolled["sha256_fingerprint"], fp_a);
        let expected_fields = [
            "organization_id",
            "node_id",
            "sha256_fingerprint",
            "state",
            "revision",
            "updated_by",
            "updated_at",
            "revoked_by",
            "revoked_at",
        ]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
        let response_fields = enrolled
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(response_fields, expected_fields);
        assert_eq!(enrolled["revision"], 1);
        let sentinel_pem = "PRIVATE_CERTIFICATE_MUST_NOT_BE_ACCEPTED_OR_ECHOED";
        let (status, error) = send(
            &admin_token,
            "POST",
            root.clone(),
            json!({"node_id":node,"sha256_fingerprint":fp_a,"certificate_pem":sentinel_pem}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(!error.to_string().contains(sentinel_pem));
        let (expiry_status, expiry_error) = send(
            &admin_token,
            "POST",
            root.clone(),
            json!({"node_id":node,"sha256_fingerprint":fp_a,"expires_at":1}),
        )
        .await;
        assert_eq!(expiry_status, StatusCode::BAD_REQUEST);
        assert!(!expiry_error.to_string().contains("expires_at"));
        for token in [&member, &reader] {
            assert_eq!(
                send(
                    token,
                    "PUT",
                    format!("{root}/{node}"),
                    json!({"sha256_fingerprint":fp_b,"expected_revision":1})
                )
                .await
                .0,
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                send(
                    token,
                    "POST",
                    format!("{root}/{node}/revoke"),
                    json!({"expected_revision":1})
                )
                .await
                .0,
                StatusCode::FORBIDDEN
            );
        }
        let (rotate_status, rotated) = send(
            &admin_token,
            "PUT",
            format!("{root}/{node}"),
            json!({"sha256_fingerprint":fp_b,"expected_revision":1}),
        )
        .await;
        assert_eq!(rotate_status, StatusCode::OK);
        assert_eq!(rotated["organization_id"], org.to_string());
        assert_eq!(rotated["node_id"], node.to_string());
        assert_eq!(rotated["sha256_fingerprint"], fp_b);
        assert_eq!(rotated["revision"], 2);
        assert_eq!(
            rotated
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            expected_fields
        );
        assert_eq!(
            send(
                &admin_token,
                "POST",
                format!("{root}/{node}/revoke"),
                json!({"expected_revision":1})
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        let (revoke_status, revoked) = send(
            &admin_token,
            "POST",
            format!("{root}/{node}/revoke"),
            json!({"expected_revision":2}),
        )
        .await;
        assert_eq!(revoke_status, StatusCode::OK);
        assert_eq!(revoked["organization_id"], org.to_string());
        assert_eq!(revoked["node_id"], node.to_string());
        assert_eq!(revoked["sha256_fingerprint"], fp_b);
        assert_eq!(revoked["state"], "revoked");
        assert_eq!(revoked["revision"], 3);
        assert_eq!(
            revoked
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            expected_fields
        );
        let (other_org, other_owner_token) = store
            .bootstrap(
                "Other",
                "other-owner",
                &Secret::new("synthetic other owner password".into()),
            )
            .unwrap();
        assert_eq!(
            send(
                &owner_token,
                "PUT",
                format!("/v1/orgs/{other_org}/node-certificates/{node}"),
                json!({"sha256_fingerprint":fp_a,"expected_revision":1})
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        let (other_status, other_pin) = send(
            &other_owner_token,
            "POST",
            format!("/v1/orgs/{other_org}/node-certificates"),
            json!({"node_id":node,"sha256_fingerprint":fp_b}),
        )
        .await;
        assert_eq!(other_status, StatusCode::CREATED);
        assert_eq!(other_pin["organization_id"], other_org.to_string());
        assert_eq!(other_pin["node_id"], node.to_string());
        assert_eq!(other_pin["sha256_fingerprint"], fp_b);
        assert!(store.open(org).unwrap().verify_audit().is_ok());
    }
}
