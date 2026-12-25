//! Manual cross-machine inbox. Dedicated receiver tokens are never ordinary API principals.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    routing::{get, post, put},
};
use botbook_core::{
    Error, Secret, Uuid,
    collaboration::{BridgeEnvelope, BridgeReceipt},
};
use botbook_store::{
    Store,
    bridges::{BridgeInbox, BridgeOutbox, BridgeSend},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Grant {
    expires_at: i64,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    origin: String,
    #[schema(value_type=String,format=Password,write_only)]
    receiver_token: Secret,
    #[serde(default)]
    additional_ca_pem: Option<String>,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Prepare {
    content: String,
    ttl_seconds: u32,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    room_id: Option<Uuid>,
}

#[utoipa::path(post,path="/v1/orgs/{org}/bridges/{bridge}/grants",params(("org"=Uuid,Path),("bridge"=Uuid,Path)),request_body=Grant,responses((status=201,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn grant(
    State(state): State<ApiState>,
    Path((org, bridge)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Grant>, JsonRejection>,
) -> Result<(StatusCode, HeaderMap, Json<Value>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let issued = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.issue_bridge_grant(&actor, bridge, body.expires_at)
    })
    .await?;
    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response_headers.insert(header::PRAGMA, header::HeaderValue::from_static("no-cache"));
    Ok((
        StatusCode::CREATED,
        response_headers,
        Json(
            json!({"token_id":issued.token_id,"token":issued.token.expose(),"expires_at":issued.expires_at}),
        ),
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/grants/{token}/revoke",params(("org"=Uuid,Path),("token"=Uuid,Path)),responses((status=204),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn revoke(
    State(state): State<ApiState>,
    Path((org, token)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.revoke_bridge_grant(&actor, token)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/inbox",params(("org"=Uuid,Path)),request_body=BridgeEnvelope,responses((status=202,body=BridgeReceipt),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn receive(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<BridgeEnvelope>, JsonRejection>,
) -> Result<(StatusCode, Json<BridgeReceipt>), ApiError> {
    let Json(envelope) = body.map_err(|_| Error::InvalidInput)?;
    let token = bearer(&headers)?;
    if envelope.destination_organization_id != org {
        return Err(Error::Forbidden.into());
    }
    if let Some(value) = headers.get("x-organization-id") {
        let id = value
            .to_str()
            .ok()
            .and_then(|v| Uuid::parse_str(v).ok())
            .ok_or(Error::InvalidInput)?;
        if id != org {
            return Err(Error::Forbidden.into());
        }
    }
    // Anonymous grant traffic is bounded here; the grant token is verified inside the job.
    let permit = RECEIVE_SLOTS
        .try_acquire()
        .map_err(|_| Error::RateLimited)?;
    // Bypass ordinary authenticate solely for the hash-only, immutable bridge-purpose grant path.
    let reservation = state.store.api_operation()?;
    let received = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let _reservation = reservation;
        let mut database = state.store.open(org)?;
        database.receive_bridge_message(&token, &envelope)
    })
    .await
    .map_err(|_| ApiError(Error::Storage))??;
    Ok((
        StatusCode::ACCEPTED,
        Json(BridgeReceipt {
            message_id: received.envelope.message_id,
            state: received.state,
        }),
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/bridges/inbox",params(("org"=Uuid,Path)),responses((status=200,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn inbox(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<BridgeInbox>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.bridge_inbox(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/inbox/{message}/review",params(("org"=Uuid,Path),("message"=Uuid,Path)),request_body=Review,responses((status=200,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn review(
    State(state): State<ApiState>,
    Path((org, message)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Review>, JsonRejection>,
) -> Result<Json<BridgeInbox>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.review_bridge_message(&actor, message, body.room_id)
        })
        .await?,
    ))
}
#[utoipa::path(put,path="/v1/orgs/{org}/bridges/{bridge}/target",params(("org"=Uuid,Path),("bridge"=Uuid,Path)),request_body=Target,responses((status=204),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn target(
    State(state): State<ApiState>,
    Path((org, bridge)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Target>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let secret = body.receiver_token;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.configure_bridge_target(
            &actor,
            bridge,
            &body.origin,
            &secret,
            body.additional_ca_pem.as_deref(),
        )
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/{bridge}/outbox",params(("org"=Uuid,Path),("bridge"=Uuid,Path)),request_body=Prepare,responses((status=201,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn prepare(
    State(state): State<ApiState>,
    Path((org, bridge)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Prepare>, JsonRejection>,
) -> Result<(StatusCode, Json<BridgeOutbox>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    Ok((
        StatusCode::CREATED,
        Json(
            db(state.store, org, bearer(&headers)?, move |db, actor| {
                db.prepare_bridge_message(&actor, bridge, &key, &body.content, body.ttl_seconds)
            })
            .await?,
        ),
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/bridges/outbox",params(("org"=Uuid,Path)),responses((status=200,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn outbox(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<BridgeOutbox>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.bridge_outbox(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/outbox/{message}/retry",params(("org"=Uuid,Path),("message"=Uuid,Path)),responses((status=200,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn retry(
    State(state): State<ApiState>,
    Path((org, message)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<BridgeOutbox>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.retry_bridge_message(&actor, message)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/outbox/{message}/reconcile",params(("org"=Uuid,Path),("message"=Uuid,Path)),responses((status=200,body=Value),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn reconcile(
    State(state): State<ApiState>,
    Path((org, message)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<BridgeOutbox>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.reconcile_bridge_message(&actor, message)
        })
        .await?,
    ))
}

#[derive(Debug, Serialize, ToSchema)]
pub(super) struct BridgeSendResult {
    message_id: Uuid,
    /// delivered means durably journaled remotely, not published or executed.
    state: String,
    receipt: Option<BridgeReceipt>,
}
static SEND_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
static RECEIVE_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);

/// Reserve lifecycle work before spawning. Dropping an HTTP handler drops its JoinHandle, which
/// detaches this bounded job; it still records delivery evidence and blocks daemon shutdown.
fn start_send<F, Fut>(
    store: Store,
    org: Uuid,
    token: Secret,
    message: Uuid,
    attempt: F,
) -> botbook_core::Result<tokio::task::JoinHandle<botbook_core::Result<BridgeSendResult>>>
where
    F: FnOnce(BridgeSend) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = botbook_core::Result<BridgeReceipt>> + Send + 'static,
{
    let permit = SEND_SLOTS.try_acquire().map_err(|_| Error::RateLimited)?;
    let reservation = store.api_operation()?;
    Ok(tokio::spawn(async move {
        let _permit = permit;
        let _reservation = reservation;
        let claim_store = store.clone();
        let (actor, claim) = tokio::task::spawn_blocking(move || {
            let mut database = claim_store.open(org)?;
            let actor = database.authenticate(&token)?;
            let claim = database.claim_bridge_message(&actor, message)?;
            Ok::<_, Error>((actor, claim))
        })
        .await
        .map_err(|_| Error::Storage)??;
        let receipt = attempt(claim).await.and_then(|receipt| {
            if receipt.message_id == message
                && matches!(
                    receipt.state.as_str(),
                    "pending_review" | "accepted" | "rejected"
                )
            {
                Ok(receipt)
            } else {
                Err(Error::ChannelUnavailable)
            }
        });
        let delivered = receipt.is_ok();
        let delivery_error = receipt.as_ref().err().cloned();
        // Use the exact authenticated claimant after the side effect. A concurrent revocation
        // stops new claims but must not prevent recording this attempt's durable result.
        tokio::task::spawn_blocking(move || {
            if let Some(error) = delivery_error {
                store.diagnostics().record(
                    botbook_core::diagnostics::DiagnosticKind::BridgeFailure,
                    botbook_core::diagnostics::Severity::Error,
                    Some(&error),
                    Some(org),
                    None,
                );
            }
            store
                .open(org)?
                .finish_bridge_message(&actor, message, delivered)
        })
        .await
        .map_err(|_| Error::Storage)??;
        Ok(BridgeSendResult {
            message_id: message,
            state: if delivered { "delivered" } else { "uncertain" }.into(),
            receipt: receipt.ok(),
        })
    }))
}
async fn deliver(claim: BridgeSend) -> botbook_core::Result<BridgeReceipt> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::Storage)?
        .as_secs();
    let now = i64::try_from(now).map_err(|_| Error::Storage)?;
    let client = botbook_channels::organization_bridge::OrganizationBridge::new(
        &claim.origin,
        claim.envelope.destination_organization_id,
        claim.envelope.destination_node_id,
        claim.token,
        claim.additional_ca_pem.as_deref().map(str::as_bytes),
    )?;
    client.send_manual(&claim.envelope, now).await
}
#[utoipa::path(post,path="/v1/orgs/{org}/bridges/outbox/{message}/send",params(("org"=Uuid,Path),("message"=Uuid,Path)),responses((status=202,body=BridgeSendResult),(status=401),(status=403),(status=409),(status=429)),security(("bearer"=[])))]
pub(super) async fn send(
    State(state): State<ApiState>,
    Path((org, message)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<BridgeSendResult>), ApiError> {
    let token = bearer(&headers)?;
    // Authenticate before taking one of the bounded send slots.
    db(state.store.clone(), org, token.clone(), |_, _| Ok(())).await?;
    let job = start_send(state.store, org, token, message, deliver)?;
    let result = job.await.map_err(|_| Error::Storage)??;
    Ok((StatusCode::ACCEPTED, Json(result)))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/bridges/{bridge}/grants", post(grant))
        .route("/v1/orgs/{org}/bridges/grants/{token}/revoke", post(revoke))
        .route("/v1/orgs/{org}/bridges/inbox", get(inbox).post(receive))
        .route(
            "/v1/orgs/{org}/bridges/inbox/{message}/review",
            post(review),
        )
        .route("/v1/orgs/{org}/bridges/{bridge}/target", put(target))
        .route("/v1/orgs/{org}/bridges/{bridge}/outbox", post(prepare))
        .route("/v1/orgs/{org}/bridges/outbox", get(outbox))
        .route("/v1/orgs/{org}/bridges/outbox/{message}/retry", post(retry))
        .route(
            "/v1/orgs/{org}/bridges/outbox/{message}/reconcile",
            post(reconcile),
        )
        .route("/v1/orgs/{org}/bridges/outbox/{message}/send", post(send))
        // Escaped JSON can exceed the content byte limit (e.g. 32 KiB of newlines).
        .layer(DefaultBodyLimit::max(256 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope, collaboration::BridgeCapability};
    use botbook_store::Store;
    use tower::ServiceExt;
    fn time() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .try_into()
            .unwrap()
    }
    struct Fixture {
        _dir: tempfile::TempDir,
        store: Store,
        org: Uuid,
        owner: Secret,
        member: Secret,
        bridge: Uuid,
        envelope: BridgeEnvelope,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::new(dir.path()).unwrap();
            let (org, owner) = store
                .bootstrap(
                    "Receiver",
                    "owner",
                    &Secret::new("receiver fixture password".into()),
                )
                .unwrap();
            let mut database = store.open(org).unwrap();
            let actor = database.authenticate(&owner).unwrap();
            let member = database
                .create_user(
                    &actor,
                    "member",
                    &Secret::new("member fixture password".into()),
                    Role::Member,
                    Scope::Write,
                )
                .unwrap();
            let node = Uuid::new_v4();
            let source = Uuid::new_v4();
            let source_node = Uuid::new_v4();
            database
                .bind_organization_node(&actor, node, "receiver machine")
                .unwrap();
            let bridge = database
                .create_cross_organization_bridge(
                    &actor,
                    source,
                    source_node,
                    &[BridgeCapability::ManualMessages],
                )
                .unwrap()
                .id;
            database
                .set_cross_organization_bridge_enabled(&actor, bridge, true, 0)
                .unwrap();
            let envelope = BridgeEnvelope {
                message_id: Uuid::new_v4(),
                source_organization_id: source,
                source_node_id: source_node,
                destination_organization_id: org,
                destination_node_id: node,
                content: "Foreign content remains pending review".into(),
                created_at: time(),
                expires_at: time() + 3600,
            };
            Self {
                _dir: dir,
                store,
                org,
                owner,
                member,
                bridge,
                envelope,
            }
        }
        fn path(&self, suffix: &str) -> String {
            format!("/v1/orgs/{}/bridges{suffix}", self.org)
        }
    }
    async fn call(
        app: &Router,
        method: &str,
        path: &str,
        token: Option<&Secret>,
        body: Option<Value>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {}", token.expose()));
        }
        let body = if let Some(body) = body {
            request = request.header("content-type", "application/json");
            Body::from(body.to_string())
        } else {
            Body::empty()
        };
        let response = app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
        (
            status,
            headers,
            if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            },
        )
    }
    #[tokio::test]
    async fn receiver_grant_is_no_store_and_cannot_authenticate_ordinary_api_or_inbox_listing() {
        let f = Fixture::new();
        let app = crate::router(f.store.clone());
        let path = f.path(&format!("/{}/grants", f.bridge));
        let body = json!({"expires_at":time()+3600});
        assert_eq!(
            call(&app, "POST", &path, None, Some(body.clone())).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&app, "POST", &path, Some(&f.member), Some(body.clone()))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        let (status, headers, grant) = call(&app, "POST", &path, Some(&f.owner), Some(body)).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        let token = Secret::new(grant["token"].as_str().unwrap().into());
        for path in [
            f.path("/inbox"),
            format!("/v1/orgs/{}/collaboration/rooms", f.org),
        ] {
            assert_eq!(
                call(&app, "GET", &path, Some(&token), None).await.0,
                StatusCode::UNAUTHORIZED
            );
        }
        // A general bearer is not accepted by the dedicated receiver credential path.
        let envelope = serde_json::to_value(&f.envelope).unwrap();
        assert_eq!(
            call(
                &app,
                "POST",
                &f.path("/inbox"),
                Some(&f.owner),
                Some(envelope.clone())
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &f.path("/inbox"),
                Some(&token),
                Some(envelope)
            )
            .await
            .0,
            StatusCode::ACCEPTED
        );
        let revoke = f.path(&format!(
            "/grants/{}/revoke",
            grant["token_id"].as_str().unwrap()
        ));
        assert_eq!(
            call(&app, "POST", &revoke, Some(&f.owner), None).await.0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &f.path("/inbox"),
                Some(&token),
                Some(serde_json::to_value(&f.envelope).unwrap())
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
    }
    #[tokio::test]
    async fn inbox_dedup_and_manual_accept_preserve_foreign_source_without_impersonation() {
        let f = Fixture::new();
        let app = crate::router(f.store.clone());
        let mut database = f.store.open(f.org).unwrap();
        let actor = database.authenticate(&f.owner).unwrap();
        let token = database
            .issue_bridge_grant(&actor, f.bridge, time() + 3600)
            .unwrap()
            .token;
        let path = f.path("/inbox");
        let envelope = serde_json::to_value(&f.envelope).unwrap();
        let (_, _, receipt) = call(&app, "POST", &path, Some(&token), Some(envelope.clone())).await;
        assert_eq!(receipt["state"], "pending_review");
        assert_eq!(
            call(&app, "POST", &path, Some(&token), Some(envelope.clone()))
                .await
                .0,
            StatusCode::ACCEPTED
        );
        let mut changed = envelope;
        changed["content"] = json!("changed");
        assert_eq!(
            call(&app, "POST", &path, Some(&token), Some(changed))
                .await
                .0,
            StatusCode::CONFLICT
        );
        let room = database.collaboration_rooms(&actor).unwrap()[0].id;
        assert!(
            database
                .room_messages(&actor, room, None, 100)
                .unwrap()
                .messages
                .is_empty()
        );
        let path = f.path(&format!("/inbox/{}/review", f.envelope.message_id));
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&f.member),
                Some(json!({"room_id":room}))
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&f.owner),
                Some(json!({"room_id":room,"author":"foreign-agent"}))
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        let (status, _, reviewed) = call(
            &app,
            "POST",
            &path,
            Some(&f.owner),
            Some(json!({"room_id":room})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reviewed["state"], "accepted");
        assert_eq!(
            reviewed["envelope"]["source_organization_id"],
            f.envelope.source_organization_id.to_string()
        );
        let history = database.room_messages(&actor, room, None, 100).unwrap();
        assert_eq!(history.messages.len(), 1);
        assert_eq!(
            history.messages[0].author,
            botbook_core::collaboration::CollaborationAuthor::Bridge {
                bridge_id: f.bridge,
                reviewed_by: actor.user_id
            }
        );
        assert_eq!(
            reviewed["room_message_id"],
            history.messages[0].id.to_string()
        );
        assert!(database.verify_audit().is_ok());
    }
    #[tokio::test]
    async fn escaped_maximum_content_is_accepted_with_bounded_json_body() {
        let mut f = Fixture::new();
        let app = crate::router(f.store.clone());
        let mut database = f.store.open(f.org).unwrap();
        let actor = database.authenticate(&f.owner).unwrap();
        let token = database
            .issue_bridge_grant(&actor, f.bridge, time() + 3600)
            .unwrap()
            .token;
        f.envelope.content = "\0".repeat(32767) + "x";
        let body = serde_json::to_value(&f.envelope).unwrap();
        assert!(body.to_string().len() > 192 * 1024);
        assert_eq!(
            call(&app, "POST", &f.path("/inbox"), Some(&token), Some(body))
                .await
                .0,
            StatusCode::ACCEPTED
        );
        f.envelope.message_id = Uuid::new_v4();
        f.envelope.content.push('x');
        assert_eq!(
            call(
                &app,
                "POST",
                &f.path("/inbox"),
                Some(&token),
                Some(serde_json::to_value(&f.envelope).unwrap())
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
    }
    fn outbound(f: &Fixture, key: &str) -> Uuid {
        let mut database = f.store.open(f.org).unwrap();
        let actor = database.authenticate(&f.owner).unwrap();
        database
            .configure_bridge_target(
                &actor,
                f.bridge,
                "https://remote.example",
                &Secret::new("dedicated receiver fixture credential".into()),
                None,
            )
            .unwrap();
        database
            .prepare_bridge_message(
                &actor,
                f.bridge,
                key,
                "Explicit manual outbound content",
                3600,
            )
            .unwrap()
            .envelope
            .message_id
    }
    #[tokio::test]
    async fn cancelled_send_handler_stays_tracked_and_finalizes_after_claimant_revocation() {
        let f = Fixture::new();
        let message = outbound(&f, "cancelled-send");
        let mut database = f.store.open(f.org).unwrap();
        let actor = database.authenticate(&f.owner).unwrap();
        let observer_token = database
            .create_user(
                &actor,
                "observer-admin",
                &Secret::new("observer fixture password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let observer = database.authenticate(&observer_token).unwrap();
        let started = std::sync::Arc::new(tokio::sync::Notify::new());
        let release = std::sync::Arc::new(tokio::sync::Notify::new());
        let ready = started.clone();
        let wait = release.clone();
        let job = start_send(
            f.store.clone(),
            f.org,
            f.owner.clone(),
            message,
            move |claim| async move {
                ready.notify_one();
                wait.notified().await;
                Ok(BridgeReceipt {
                    message_id: claim.envelope.message_id,
                    state: "pending_review".into(),
                })
            },
        )
        .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        drop(job); // What happens when an HTTP handler is cancelled while awaiting its job.
        assert_eq!(f.store.pending_api_operations().unwrap(), 1);
        database.revoke_token(&actor, actor.token_id).unwrap();
        f.store.close_api().unwrap();
        assert_eq!(f.store.pending_api_operations().unwrap(), 1);
        release.notify_one();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while f.store.pending_api_operations().unwrap() > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            database.bridge_outbox(&observer).unwrap()[0].state,
            "delivered"
        );
    }
    #[tokio::test]
    async fn a_failed_or_invalid_receipt_is_uncertain_and_does_not_trigger_another_attempt() {
        let f = Fixture::new();
        for (key, invalid_receipt) in [("failed-send", false), ("wrong-receipt", true)] {
            let message = outbound(&f, key);
            let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let counter = attempts.clone();
            let result = start_send(
                f.store.clone(),
                f.org,
                f.owner.clone(),
                message,
                move |_claim| async move {
                    counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if invalid_receipt {
                        Ok(BridgeReceipt {
                            message_id: Uuid::new_v4(),
                            state: "accepted".into(),
                        })
                    } else {
                        Err(Error::ChannelUnavailable)
                    }
                },
            )
            .unwrap()
            .await
            .unwrap()
            .unwrap();
            assert_eq!(result.state, "uncertain");
            assert!(result.receipt.is_none());
            assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
            let failed_attempts = attempts.clone();
            let retry = start_send(
                f.store.clone(),
                f.org,
                f.owner.clone(),
                message,
                move |_claim| async move {
                    failed_attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Err(Error::ChannelUnavailable)
                },
            )
            .unwrap()
            .await
            .unwrap();
            assert!(matches!(retry, Err(Error::Conflict)));
            assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
        }
    }
}
