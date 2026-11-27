use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{Error, Secret, Uuid};
use botbook_store::{InboundWebhook, InboundWebhookSetup, WebhookAccepted};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

fn required_header<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, Error> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .filter(|value| value.len() <= 256)
        .ok_or(Error::Unauthorized)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateWebhook {
    name: String,
    room_id: Uuid,
    agent_id: Uuid,
    #[schema(value_type=String,write_only)]
    signing_secret: Secret,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetWebhookEnabled {
    enabled: bool,
    revision: u64,
}

// Utoipa consumes this schema; the handler deliberately processes exact raw Bytes instead.
#[allow(dead_code)]
#[derive(ToSchema)]
pub(super) struct WebhookPayload {
    text: String,
}

#[derive(Serialize, ToSchema)]
pub(super) struct WebhookView {
    id: Uuid,
    name: String,
    room_id: Uuid,
    agent_id: Uuid,
    enabled: bool,
    revision: u64,
    created_at: i64,
}

impl From<InboundWebhook> for WebhookView {
    fn from(value: InboundWebhook) -> Self {
        Self {
            id: value.id,
            name: value.name,
            room_id: value.room_id,
            agent_id: value.agent_id,
            enabled: value.enabled,
            revision: value.revision,
            created_at: value.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(super) struct WebhookAcceptedView {
    message_id: Uuid,
    task_id: Uuid,
    duplicate: bool,
}

impl From<WebhookAccepted> for WebhookAcceptedView {
    fn from(value: WebhookAccepted) -> Self {
        Self {
            message_id: value.message_id,
            task_id: value.task_id,
            duplicate: value.duplicate,
        }
    }
}

#[utoipa::path(get,path="/v1/orgs/{org}/webhooks",params(("org"=Uuid,Path)),responses((status=200,body=Vec<WebhookView>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<WebhookView>>, ApiError> {
    let values = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.inbound_webhooks(&actor)
    })
    .await?;
    Ok(Json(values.into_iter().map(WebhookView::from).collect()))
}

#[utoipa::path(post,path="/v1/orgs/{org}/webhooks",params(("org"=Uuid,Path)),request_body=CreateWebhook,responses((status=201,body=WebhookView),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateWebhook>, JsonRejection>,
) -> Result<(StatusCode, Json<WebhookView>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let result = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_inbound_webhook(
            &actor,
            &InboundWebhookSetup {
                name: &body.name,
                room_id: body.room_id,
                agent_id: body.agent_id,
                signing_secret: &body.signing_secret,
            },
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(result.into())))
}

#[utoipa::path(post,path="/v1/orgs/{org}/webhooks/{webhook}/enabled",params(("org"=Uuid,Path),("webhook"=Uuid,Path)),request_body=SetWebhookEnabled,responses((status=200,body=WebhookView),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn enabled(
    State(state): State<ApiState>,
    Path((org, webhook)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetWebhookEnabled>, JsonRejection>,
) -> Result<Json<WebhookView>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let value = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_inbound_webhook_enabled(&actor, webhook, body.enabled, body.revision)
    })
    .await?;
    Ok(Json(value.into()))
}

#[utoipa::path(post,path="/v1/orgs/{org}/webhooks/{webhook}/events",params(("org"=Uuid,Path),("webhook"=Uuid,Path)),request_body=WebhookPayload,responses((status=200,body=WebhookAcceptedView),(status=400),(status=401),(status=403),(status=409),(status=429)))]
pub(super) async fn receive(
    State(state): State<ApiState>,
    Path((org, webhook)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<WebhookAcceptedView>, ApiError> {
    let timestamp = required_header(&headers, "x-botbook-timestamp")?.to_owned();
    let event_id = required_header(&headers, "x-botbook-event-id")?.to_owned();
    let signature = required_header(&headers, "x-botbook-signature")?.to_owned();
    let reservation = state.store.api_operation()?;
    let accepted = tokio::task::spawn_blocking(move || {
        let _reservation = reservation;
        let mut db = state.store.open(org)?;
        db.accept_inbound_webhook(webhook, &timestamp, &event_id, &signature, &body)
    })
    .await
    .map_err(|_| ApiError(Error::Storage))??;
    Ok(Json(accepted.into()))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/webhooks", get(list).post(create))
        .route("/v1/orgs/{org}/webhooks/{webhook}/enabled", post(enabled))
        .route(
            "/v1/orgs/{org}/webhooks/{webhook}/events",
            post(receive).layer(DefaultBodyLimit::max(32 * 1024)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::collaboration::CollaborationRoomKind;
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::Sha256;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tower::ServiceExt;

    fn signed(secret: &str, timestamp: &str, event_id: &str, body: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(b"botbook-webhook-v1\n");
        mac.update(timestamp.as_bytes());
        mac.update(b"\n");
        mac.update(event_id.as_bytes());
        mac.update(b"\n");
        mac.update(body);
        let signature = mac.finalize().into_bytes();
        let encoded: String = signature.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("sha256={encoded}")
    }

    fn event_request(
        org: Uuid,
        webhook: Uuid,
        timestamp: &str,
        event_id: &str,
        signature: &str,
        body: &[u8],
    ) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(format!("/v1/orgs/{org}/webhooks/{webhook}/events"))
            .header("x-botbook-timestamp", timestamp)
            .header("x-botbook-event-id", event_id)
            .header("x-botbook-signature", signature)
            .body(Body::from(body.to_vec()))
            .unwrap()
    }

    #[tokio::test]
    async fn public_webhook_route_rejects_bad_signature_before_json_parse() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap("Test", "owner", &Secret::new("owner password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let room = db
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| room.kind == CollaborationRoomKind::Organization)
            .unwrap()
            .id;
        let agent = db.agents(&actor).unwrap()[0].id;
        let secret = Secret::new("synthetic API signing secret with sufficient length".into());
        let config = db
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "api-fixture",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &secret,
                },
            )
            .unwrap();
        db.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        drop(db);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let request = Request::builder()
            .method("POST")
            .uri(format!("/v1/orgs/{org}/webhooks/{}/events", config.id))
            .header("x-botbook-timestamp", timestamp)
            .header("x-botbook-event-id", "fixture-1")
            .header(
                "x-botbook-signature",
                "sha256=0000000000000000000000000000000000000000000000000000000000000000",
            )
            .body(Body::from("not json"))
            .unwrap();
        let response = crate::router(store).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn public_webhook_route_accepts_signed_event_and_returns_fixed_durable_task() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Webhook route test",
                "owner",
                &Secret::new("owner password".into()),
            )
            .unwrap();
        let (other_org, other_token) = store
            .bootstrap(
                "Webhook cross-org test",
                "other owner",
                &Secret::new("other owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let room = db
            .collaboration_rooms(&actor)
            .unwrap()
            .into_iter()
            .find(|room| room.kind == CollaborationRoomKind::Organization)
            .unwrap()
            .id;
        let agent = db.agents(&actor).unwrap()[0].id;
        let secret = "synthetic API signing secret with sufficient length";
        let config = db
            .create_inbound_webhook(
                &actor,
                &InboundWebhookSetup {
                    name: "api-result-fixture",
                    room_id: room,
                    agent_id: agent,
                    signing_secret: &Secret::new(secret.into()),
                },
            )
            .unwrap();
        db.set_inbound_webhook_enabled(&actor, config.id, true, config.revision)
            .unwrap();
        drop(db);

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let event_id = "route-fixture-1";
        let body = br#"{"text":"signed webhook task input"}"#;
        let signature = signed(secret, &timestamp, event_id, body);
        let app = crate::router(store.clone());
        let response = app
            .clone()
            .oneshot(event_request(
                org, config.id, &timestamp, event_id, &signature, body,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let accepted: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(accepted["duplicate"], false);
        let task_id: Uuid = serde_json::from_value(accepted["task_id"].clone()).unwrap();
        let message_id: Uuid = serde_json::from_value(accepted["message_id"].clone()).unwrap();

        let duplicate = app
            .clone()
            .oneshot(event_request(
                org, config.id, &timestamp, event_id, &signature, body,
            ))
            .await
            .unwrap();
        assert_eq!(duplicate.status(), StatusCode::OK);
        let duplicate: serde_json::Value =
            serde_json::from_slice(&to_bytes(duplicate.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(duplicate["duplicate"], true);
        assert_eq!(duplicate["task_id"], accepted["task_id"]);
        assert_eq!(duplicate["message_id"], accepted["message_id"]);

        let cross_org = app
            .clone()
            .oneshot(event_request(
                other_org, config.id, &timestamp, event_id, &signature, body,
            ))
            .await
            .unwrap();
        assert_eq!(cross_org.status(), StatusCode::NOT_FOUND);
        let other_db = store.open(other_org).unwrap();
        let other_actor = other_db.authenticate(&other_token).unwrap();
        assert!(
            other_db
                .list_tasks(&other_actor, None, None, 10)
                .unwrap()
                .tasks
                .is_empty()
        );

        let db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let task = db.task(&actor, task_id).unwrap();
        assert_eq!(task.agent_id, agent, "payload cannot choose another agent");
        assert!(matches!(&task.execution, botbook_core::Execution::Agent));
        assert!(task.input.contains("Untrusted external webhook payload"));
        assert!(task.input.contains("signed webhook task input"));
        let messages = db.room_messages(&actor, room, None, 10).unwrap();
        assert!(messages.messages.iter().any(|message| {
            message.id == message_id
                && message.room_id == room
                && message.content == "signed webhook task input"
        }));
        let tasks = db.list_tasks(&actor, None, None, 10).unwrap();
        assert_eq!(
            tasks.tasks.iter().filter(|task| task.id == task_id).count(),
            1,
            "replay must not enqueue another task"
        );
        db.verify_audit().unwrap();
    }

    #[tokio::test]
    async fn public_webhook_route_caps_oversized_raw_body_before_handler() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Webhook body cap test",
                "owner",
                &Secret::new("owner password".into()),
            )
            .unwrap();
        let webhook = Uuid::new_v4();
        let request = Request::builder()
            .method("POST")
            .uri(format!("/v1/orgs/{org}/webhooks/{webhook}/events"))
            .body(Body::from(vec![b'x'; 32 * 1024 + 1]))
            .unwrap();
        let response = crate::router(store.clone()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

        let db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        assert!(
            db.list_tasks(&actor, None, None, 10)
                .unwrap()
                .tasks
                .is_empty()
        );
        db.verify_audit().unwrap();
    }
}
