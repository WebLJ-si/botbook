use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{Error, Secret, TelegramConfig, TelegramDelivery, TelegramSetup, Uuid};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTelegram {
    name: String,
    session_id: Uuid,
    chat_id: i64,
    allowed_users: Vec<u64>,
    #[schema(value_type=String,write_only)]
    bot_token: Secret,
    #[schema(value_type=String,write_only)]
    service_token: Secret,
    #[serde(default = "super::approval_default")]
    require_approval: bool,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceToken {
    #[schema(value_type=String,write_only)]
    service_token: Secret,
}
#[utoipa::path(get,path="/v1/orgs/{org}/channels/telegram",params(("org"=Uuid,Path)),responses((status=200,body=Vec<TelegramConfig>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<TelegramConfig>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.telegram_channels(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/channels/telegram",params(("org"=Uuid,Path)),request_body=CreateTelegram,responses((status=201,body=TelegramConfig),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateTelegram>, JsonRejection>,
) -> Result<(StatusCode, Json<TelegramConfig>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let result = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_telegram(
            &actor,
            &TelegramSetup {
                name: &body.name,
                session_id: body.session_id,
                chat_id: body.chat_id,
                allowed_users: &body.allowed_users,
                bot_token: &body.bot_token,
                service_token: &body.service_token,
                require_approval: body.require_approval,
            },
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}
#[utoipa::path(get,path="/v1/orgs/{org}/channels/telegram/{channel}",params(("org"=Uuid,Path),("channel"=Uuid,Path)),responses((status=200,body=TelegramConfig),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn channel(
    State(state): State<ApiState>,
    Path((org, channel)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<TelegramConfig>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.telegram(&actor, channel)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/channels/telegram/{channel}/service-token",params(("org"=Uuid,Path),("channel"=Uuid,Path)),request_body=ServiceToken,responses((status=204),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn rotate(
    State(state): State<ApiState>,
    Path((org, channel)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<ServiceToken>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.rotate_telegram_service_token(&actor, channel, &body.service_token)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Activation {
    enabled: bool,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    delivered: bool,
}
#[utoipa::path(post,path="/v1/orgs/{org}/channels/telegram/{channel}/enabled",params(("org"=Uuid,Path),("channel"=Uuid,Path)),request_body=Activation,responses((status=204),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn enable(
    State(state): State<ApiState>,
    Path((org, channel)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Activation>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_telegram_enabled(&actor, channel, body.enabled)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[utoipa::path(get,path="/v1/orgs/{org}/channels/telegram/{channel}/deliveries",params(("org"=Uuid,Path),("channel"=Uuid,Path)),responses((status=200,body=Vec<TelegramDelivery>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn deliveries(
    State(state): State<ApiState>,
    Path((org, channel)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Vec<TelegramDelivery>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.telegram_deliveries(&actor, channel)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/channels/telegram/{channel}/deliveries/{delivery}/resolve",params(("org"=Uuid,Path),("channel"=Uuid,Path),("delivery"=Uuid,Path)),request_body=Resolution,responses((status=204),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn resolve(
    State(state): State<ApiState>,
    Path((org, channel, delivery)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Resolution>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.resolve_telegram_delivery(&actor, channel, delivery, body.delivered)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/channels/telegram", get(list).post(create))
        .route("/v1/orgs/{org}/channels/telegram/{channel}", get(channel))
        .route(
            "/v1/orgs/{org}/channels/telegram/{channel}/service-token",
            post(rotate),
        )
        .route(
            "/v1/orgs/{org}/channels/telegram/{channel}/enabled",
            post(enable),
        )
        .route(
            "/v1/orgs/{org}/channels/telegram/{channel}/deliveries",
            get(deliveries),
        )
        .route(
            "/v1/orgs/{org}/channels/telegram/{channel}/deliveries/{delivery}/resolve",
            post(resolve),
        )
}
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope};
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    #[tokio::test]
    async fn activation_and_uncertain_resolution_are_admin_only_without_starting_transport() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member = db
            .create_user(
                &owner,
                "service",
                &Secret::new("service test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let session = db.create_session(&owner, None, "Channel", false).unwrap();
        let config = db
            .create_telegram(
                &owner,
                &TelegramSetup {
                    name: "reference",
                    session_id: session.id,
                    chat_id: 123,
                    allowed_users: &[456],
                    bot_token: &Secret::new("123456:ABCDEFGHIJKLMNOPQRSTUVWXYZ_123456".into()),
                    service_token: &member,
                    require_approval: false,
                },
            )
            .unwrap();
        // Only the router is instantiated: activation must never contact a real provider in this test.
        let app = crate::router(store);
        let base = format!("/v1/orgs/{org}/channels/telegram/{}", config.id);
        let request = |method: &str, path: String, auth: &Secret, payload: Value| {
            Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", format!("Bearer {}", auth.expose()))
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap()
        };
        for (auth, status) in [
            (&member, StatusCode::FORBIDDEN),
            (&token, StatusCode::NO_CONTENT),
        ] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        format!("{base}/enabled"),
                        auth,
                        json!({"enabled":true})
                    ))
                    .await
                    .unwrap()
                    .status(),
                status
            );
        }
        let task = db
            .ingest_telegram(config.id, 1, 123, 456, "private inbound text")
            .unwrap()
            .unwrap();
        assert_eq!(db.claim().unwrap().unwrap().id, task);
        db.complete(task, "private outbound text").unwrap();
        db.stage_telegram_reply(config.id, task, &["private outbound text".into()])
            .unwrap();
        let delivery = db.claim_telegram_delivery(config.id).unwrap().unwrap();
        db.finish_telegram_delivery(config.id, delivery.id, Err(&Error::ChannelUnavailable))
            .unwrap();
        let list = format!("{base}/deliveries");
        assert_eq!(
            app.clone()
                .oneshot(request("GET", list.clone(), &member, Value::Null))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = app
            .clone()
            .oneshot(request("GET", list, &token, Value::Null))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(!text.contains("private outbound text"));
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()[0]["state"],
            "uncertain"
        );
        let resolve = format!("{base}/deliveries/{}/resolve", delivery.id);
        for (auth, status) in [
            (&member, StatusCode::FORBIDDEN),
            (&token, StatusCode::NO_CONTENT),
            (&token, StatusCode::CONFLICT),
        ] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        resolve.clone(),
                        auth,
                        json!({"delivered":true})
                    ))
                    .await
                    .unwrap()
                    .status(),
                status
            );
        }
        assert!(db.claim_telegram_delivery(config.id).unwrap().is_none());
        assert_eq!(
            app.oneshot(request(
                "POST",
                format!("{base}/enabled"),
                &token,
                json!({"enabled":false})
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::NO_CONTENT
        );
        assert!(db.telegram_runtime(config.id).is_err());
        db.verify_audit().unwrap();
    }
    #[tokio::test]
    async fn admin_configures_disabled_channel_without_credential_reflection() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member = db
            .create_user(
                &owner,
                "service",
                &Secret::new("service test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let session = db
            .create_session(&owner, None, "Test channel", false)
            .unwrap();
        let app = crate::router(store);
        let uri = format!("/v1/orgs/{org}/channels/telegram");
        let bot = "123456:ABCDEFGHIJKLMNOPQRSTUVWXYZ_123456";
        let payload = json!({"name":"reference","session_id":session.id,"chat_id":123,"allowed_users":[456],"bot_token":bot,"service_token":member.expose()});
        let request = |auth: &str, body: Value| {
            Request::builder()
                .method("POST")
                .uri(&uri)
                .header("authorization", format!("Bearer {auth}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        assert_eq!(
            app.clone()
                .oneshot(request(member.expose(), payload.clone()))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let mut elevated = payload.clone();
        elevated["service_token"] = json!(token.expose());
        assert_eq!(
            app.clone()
                .oneshot(request(token.expose(), elevated))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = app
            .clone()
            .oneshot(request(token.expose(), payload))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let text = String::from_utf8(
            to_bytes(response.into_body(), 65536)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!text.contains(bot));
        assert!(!text.contains(member.expose()));
        assert!(!text.contains("bot_token"));
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["enabled"],
            false
        );
    }
}
