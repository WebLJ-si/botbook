//! Admin-only metadata API for mailbox rules. It never polls or opens mail connections.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{
    Error, MailCredentialRotation, MailCursorReset, MailRuleActivation,
    MailRuleCreate as MailRuleConfig, MailRuleView, MailTransport, Secret, Uuid,
};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateMailRule {
    host: String,
    transport: MailTransport,
    mailbox: String,
    username: String,
    #[schema(value_type=String,format=Password,write_only)]
    credential: Secret,
    room_id: Uuid,
    agent_id: Uuid,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct DisableMailRule {
    expected_revision: u32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct EnableMailRule {
    expected_revision: u32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RotateMailCredential {
    expected_revision: u32,
    #[schema(value_type=String,format=Password,write_only)]
    credential: Secret,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ResetMailCursor {
    expected_revision: u32,
    #[schema(value_type = Option<u32>)]
    expected_uidvalidity: RequiredUidvalidity,
    expected_uid: u32,
    source_host: String,
    source_port: u16,
    source_mailbox: String,
    source_username: String,
    new_uidvalidity: u32,
    new_cursor_uid: u32,
}

/// A required JSON field whose value may explicitly be null.
#[derive(Deserialize, ToSchema)]
#[serde(transparent)]
struct RequiredUidvalidity(Option<u32>);

impl From<RequiredUidvalidity> for Option<u32> {
    fn from(value: RequiredUidvalidity) -> Self {
        value.0
    }
}

#[utoipa::path(get,path="/v1/orgs/{org}/mail/rules",params(("org"=Uuid,Path)),responses((status=200,body=Vec<MailRuleView>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<MailRuleView>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.mail_rules(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/mail/rules",params(("org"=Uuid,Path)),request_body=CreateMailRule,responses((status=201,body=MailRuleView),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateMailRule>, JsonRejection>,
) -> Result<(StatusCode, Json<MailRuleView>), ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_mail_rule(
            &actor,
            &MailRuleConfig {
                host: &body.host,
                transport: body.transport,
                mailbox: &body.mailbox,
                username: &body.username,
                credential: &body.credential,
                room_id: body.room_id,
                agent_id: body.agent_id,
            },
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(view)))
}

#[utoipa::path(get,path="/v1/orgs/{org}/mail/rules/{rule}",params(("org"=Uuid,Path),("rule"=Uuid,Path)),responses((status=200,body=MailRuleView),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn status(
    State(state): State<ApiState>,
    Path((org, rule)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<MailRuleView>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.mail_rule(&actor, rule)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/mail/rules/{rule}/disable",params(("org"=Uuid,Path),("rule"=Uuid,Path)),request_body=DisableMailRule,responses((status=200,body=MailRuleView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn disable(
    State(state): State<ApiState>,
    Path((org, rule)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<DisableMailRule>, JsonRejection>,
) -> Result<Json<MailRuleView>, ApiError> {
    let revision = body.map_err(|_| Error::InvalidInput)?.0.expected_revision;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.disable_mail_rule(&actor, rule, revision)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/mail/rules/{rule}/enable",params(("org"=Uuid,Path),("rule"=Uuid,Path)),request_body=EnableMailRule,responses((status=200,body=MailRuleView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn enable(
    State(state): State<ApiState>,
    Path((org, rule)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<EnableMailRule>, JsonRejection>,
) -> Result<Json<MailRuleView>, ApiError> {
    let revision = body.map_err(|_| Error::InvalidInput)?.0.expected_revision;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.enable_mail_rule(
                &actor,
                rule,
                MailRuleActivation {
                    expected_revision: revision,
                },
            )
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/mail/rules/{rule}/credential/rotate",params(("org"=Uuid,Path),("rule"=Uuid,Path)),request_body=RotateMailCredential,responses((status=200,body=MailRuleView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn rotate_credential(
    State(state): State<ApiState>,
    Path((org, rule)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RotateMailCredential>, JsonRejection>,
) -> Result<Json<MailRuleView>, ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.rotate_mail_rule_credential(
                &actor,
                rule,
                &MailCredentialRotation {
                    expected_revision: body.expected_revision,
                    credential: &body.credential,
                },
            )
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/mail/rules/{rule}/cursor/reset",params(("org"=Uuid,Path),("rule"=Uuid,Path)),request_body=ResetMailCursor,responses((status=200,body=MailRuleView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn reset_cursor(
    State(state): State<ApiState>,
    Path((org, rule)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<ResetMailCursor>, JsonRejection>,
) -> Result<Json<MailRuleView>, ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.reset_mail_rule_cursor(
                &actor,
                rule,
                &MailCursorReset {
                    expected_revision: body.expected_revision,
                    expected_uidvalidity: body.expected_uidvalidity.into(),
                    expected_uid: body.expected_uid,
                    source_host: &body.source_host,
                    source_port: body.source_port,
                    source_mailbox: &body.source_mailbox,
                    source_username: &body.source_username,
                    new_uidvalidity: body.new_uidvalidity,
                    new_cursor_uid: body.new_cursor_uid,
                },
            )
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/mail/rules", get(list).post(create))
        .route("/v1/orgs/{org}/mail/rules/{rule}", get(status))
        .route("/v1/orgs/{org}/mail/rules/{rule}/enable", post(enable))
        .route("/v1/orgs/{org}/mail/rules/{rule}/disable", post(disable))
        .route(
            "/v1/orgs/{org}/mail/rules/{rule}/credential/rotate",
            post(rotate_credential),
        )
        .route(
            "/v1/orgs/{org}/mail/rules/{rule}/cursor/reset",
            post(reset_cursor),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{DriverKind, Role, Scope};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    struct Fixture {
        _directory: tempfile::TempDir,
        store: botbook_store::Store,
        org: Uuid,
        owner: Secret,
        room: Uuid,
        agent: Uuid,
    }

    impl Fixture {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let store = botbook_store::Store::new(directory.path()).unwrap();
            let (org, owner) = store
                .bootstrap(
                    "Mail fixture",
                    "owner",
                    &Secret::new("synthetic owner password".into()),
                )
                .unwrap();
            let mut db = store.open(org).unwrap();
            let actor = db.authenticate(&owner).unwrap();
            let room = db.collaboration_rooms(&actor).unwrap()[0].id;
            let profile = db
                .create_profile(&actor, "mail-agent", DriverKind::Mock, false)
                .unwrap();
            let agent = db.create_agent(&actor, "mail-agent", profile.id).unwrap();
            Self {
                _directory: directory,
                store,
                org,
                owner,
                room,
                agent: agent.id,
            }
        }
        fn path(&self) -> String {
            format!("/v1/orgs/{}/mail/rules", self.org)
        }
        fn request_body(&self) -> Value {
            json!({"host":"imap.example.test","transport":"implicit_tls","mailbox":"INBOX","username":"robot@example.test","credential":"synthetic-mail-password-never-return-this","room_id":self.room,"agent_id":self.agent})
        }
        fn user(&self, name: &str, role: Role, scope: Scope) -> Secret {
            let mut db = self.store.open(self.org).unwrap();
            let owner = db.authenticate(&self.owner).unwrap();
            db.create_user(
                &owner,
                name,
                &Secret::new("synthetic user password".into()),
                role,
                scope,
            )
            .unwrap()
        }
    }

    async fn call(
        app: &Router,
        method: &str,
        path: &str,
        token: Option<&Secret>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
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
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, value)
    }

    #[tokio::test]
    async fn mailbox_rule_routes_are_admin_only_default_off_and_never_return_credentials() {
        let fixture = Fixture::new();
        let reader = fixture.user("reader", Role::Reader, Scope::Read);
        let app = crate::router(fixture.store.clone());
        let path = fixture.path();
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.owner), None).await.0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&reader),
                Some(fixture.request_body())
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );

        let (status, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(fixture.request_body()),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["enabled"], false);
        assert_eq!(created["credential_configured"], true);
        assert_eq!(created["cursor_uid"], 0);
        assert!(created.get("credential").is_none());
        assert!(created.get("username").is_none());
        assert!(
            !created
                .to_string()
                .contains("synthetic-mail-password-never-return-this")
        );

        let rule = created["id"].as_str().unwrap();
        assert_eq!(
            call(
                &app,
                "GET",
                &format!("{path}/{rule}"),
                Some(&fixture.owner),
                None
            )
            .await
            .1,
            created
        );
        let disable = format!("{path}/{rule}/disable");
        let (status, disabled) = call(
            &app,
            "POST",
            &disable,
            Some(&fixture.owner),
            Some(json!({"expected_revision":1})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(disabled["enabled"], false);
        assert_eq!(disabled["credential_configured"], false);
        assert_eq!(disabled["revision"], 2);
        assert!(
            !disabled
                .to_string()
                .contains("synthetic-mail-password-never-return-this")
        );
        assert_eq!(
            call(&app, "GET", &path, Some(&reader), None).await.0,
            StatusCode::FORBIDDEN
        );

        let (other_org, _) = fixture
            .store
            .bootstrap(
                "Foreign mail org",
                "owner",
                &Secret::new("synthetic foreign password".into()),
            )
            .unwrap();
        let foreign_path = format!("/v1/orgs/{other_org}/mail/rules/{rule}/disable");
        assert_eq!(
            call(
                &app,
                "POST",
                &foreign_path,
                Some(&fixture.owner),
                Some(json!({"expected_revision":2}))
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(
                &app,
                "GET",
                &format!("{path}/{rule}"),
                Some(&fixture.owner),
                None
            )
            .await
            .1,
            disabled
        );
        fixture
            .store
            .open(fixture.org)
            .unwrap()
            .verify_audit()
            .unwrap();
    }

    #[tokio::test]
    async fn mailbox_rule_activation_requires_explicit_cursor_and_admin() {
        let fixture = Fixture::new();
        let reader = fixture.user("activation-reader", Role::Reader, Scope::Read);
        let app = crate::router(fixture.store.clone());
        let path = fixture.path();
        let (created_status, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(fixture.request_body()),
        )
        .await;
        assert_eq!(created_status, StatusCode::CREATED);
        let rule = created["id"].as_str().unwrap();
        let enable = format!("{path}/{rule}/enable");
        assert_eq!(
            call(
                &app,
                "POST",
                &enable,
                Some(&reader),
                Some(json!({"expected_revision":1})),
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &enable,
                Some(&fixture.owner),
                Some(json!({"expected_revision":1})),
            )
            .await
            .0,
            StatusCode::BAD_REQUEST,
            "activation must not invent a UID epoch or backlog policy"
        );

        let reset = format!("{path}/{rule}/cursor/reset");
        let (reset_status, seeded) = call(
            &app,
            "POST",
            &reset,
            Some(&fixture.owner),
            Some(json!({
                "expected_revision": 1,
                "expected_uidvalidity": null,
                "expected_uid": 0,
                "source_host": "imap.example.test",
                "source_port": 993,
                "source_mailbox": "INBOX",
                "source_username": "robot@example.test",
                "new_uidvalidity": 77,
                "new_cursor_uid": 12
            })),
        )
        .await;
        assert_eq!(reset_status, StatusCode::OK);
        let (enabled_status, enabled) = call(
            &app,
            "POST",
            &enable,
            Some(&fixture.owner),
            Some(json!({"expected_revision":seeded["revision"]})),
        )
        .await;
        assert_eq!(enabled_status, StatusCode::OK);
        assert_eq!(enabled["enabled"], true);
        assert_eq!(enabled["revision"], 3);
        assert_eq!(enabled["cursor_uidvalidity"], 77);
        assert_eq!(enabled["cursor_uid"], 12);
        assert!(enabled.get("credential").is_none());
        assert_eq!(
            call(
                &app,
                "POST",
                &enable,
                Some(&fixture.owner),
                Some(json!({"expected_revision":2})),
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
    }

    #[tokio::test]
    async fn mail_credential_rotation_is_admin_only_and_write_only() {
        let fixture = Fixture::new();
        let reader = fixture.user("rotate-reader", Role::Reader, Scope::Read);
        let app = crate::router(fixture.store.clone());
        let path = fixture.path();
        let (_, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(fixture.request_body()),
        )
        .await;
        let rule = created["id"].as_str().unwrap();
        let rotate_path = format!("{path}/{rule}/credential/rotate");
        let replacement = "rotated-mail-secret-never-return-this";
        let body = json!({"expected_revision":1,"credential":replacement});
        assert_eq!(
            call(
                &app,
                "POST",
                &rotate_path,
                Some(&reader),
                Some(body.clone())
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status_before, status_body) = call(
            &app,
            "GET",
            &format!("{path}/{rule}"),
            Some(&fixture.owner),
            None,
        )
        .await;
        assert_eq!(status_before, StatusCode::OK);
        assert_eq!(status_body["revision"], 1);
        assert_eq!(status_body["credential_configured"], true);
        assert!(status_body.get("credential").is_none());
        assert!(status_body.get("credential_ciphertext").is_none());
        assert!(status_body.get("username").is_none());
        let (status, rotated) = call(
            &app,
            "POST",
            &rotate_path,
            Some(&fixture.owner),
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(rotated["revision"], 2);
        assert_eq!(rotated["enabled"], false);
        assert_eq!(rotated["credential_configured"], true);
        assert!(rotated.get("credential").is_none());
        assert!(rotated.get("username").is_none());
        assert!(!rotated.to_string().contains(replacement));
        let (stale_rotation_status, stale_rotation_error) =
            call(&app, "POST", &rotate_path, Some(&fixture.owner), Some(body)).await;
        assert_eq!(stale_rotation_status, StatusCode::CONFLICT);
        assert!(!stale_rotation_error.to_string().contains(replacement));
        assert!(stale_rotation_error.get("credential").is_none());
        assert!(stale_rotation_error.get("credential_ciphertext").is_none());

        let disable_path = format!("{path}/{rule}/disable");
        let (stale_disable_status, stale_disable_error) = call(
            &app,
            "POST",
            &disable_path,
            Some(&fixture.owner),
            Some(json!({"expected_revision": 1})),
        )
        .await;
        assert_eq!(stale_disable_status, StatusCode::CONFLICT);
        assert!(!stale_disable_error.to_string().contains(replacement));
        assert!(stale_disable_error.get("credential").is_none());
        assert!(stale_disable_error.get("credential_ciphertext").is_none());
        fixture
            .store
            .open(fixture.org)
            .unwrap()
            .verify_audit()
            .unwrap();
    }

    #[tokio::test]
    async fn mail_rule_cursor_reset_is_admin_revision_and_source_bound() {
        let fixture = Fixture::new();
        let reader = fixture.user("cursor-reader", Role::Reader, Scope::Read);
        let app = crate::router(fixture.store.clone());
        let path = fixture.path();
        let (status, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(fixture.request_body()),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["cursor_uidvalidity"], Value::Null);
        let rule = created["id"].as_str().unwrap();
        let reset_path = format!("{path}/{rule}/cursor/reset");
        let reset = json!({
            "expected_revision": 1,
            "expected_uidvalidity": null,
            "expected_uid": 0,
            "source_host": "IMAP.EXAMPLE.TEST",
            "source_port": 993,
            "source_mailbox": "INBOX",
            "source_username": "robot@example.test",
            "new_uidvalidity": 701,
            "new_cursor_uid": 25
        });
        assert_eq!(
            call(
                &app,
                "POST",
                &reset_path,
                Some(&reader),
                Some(reset.clone())
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, seeded) = call(
            &app,
            "POST",
            &reset_path,
            Some(&fixture.owner),
            Some(reset.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(seeded["cursor_uidvalidity"], 701);
        assert_eq!(seeded["cursor_uid"], 25);
        assert_eq!(seeded["revision"], 2);
        assert!(seeded.get("username").is_none());

        let (replay_status, replay_error) = call(
            &app,
            "POST",
            &reset_path,
            Some(&fixture.owner),
            Some(reset.clone()),
        )
        .await;
        assert_eq!(replay_status, StatusCode::CONFLICT);
        assert!(
            !replay_error
                .to_string()
                .contains("synthetic-mail-password-never-return-this")
        );
        assert!(replay_error.get("credential").is_none());
        assert!(replay_error.get("credential_ciphertext").is_none());

        let mut wrong_source = reset.clone();
        wrong_source["expected_revision"] = json!(2);
        wrong_source["expected_uidvalidity"] = json!(701);
        wrong_source["expected_uid"] = json!(25);
        wrong_source["new_uidvalidity"] = json!(702);
        wrong_source["source_username"] = json!("different@example.test");
        assert_eq!(
            call(
                &app,
                "POST",
                &reset_path,
                Some(&fixture.owner),
                Some(wrong_source)
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        let mut stale = reset.clone();
        stale["expected_revision"] = json!(1);
        stale["new_uidvalidity"] = json!(702);
        assert_eq!(
            call(&app, "POST", &reset_path, Some(&fixture.owner), Some(stale))
                .await
                .0,
            StatusCode::CONFLICT
        );
        let mut omitted_old_epoch = reset;
        omitted_old_epoch
            .as_object_mut()
            .unwrap()
            .remove("expected_uidvalidity");
        omitted_old_epoch["expected_revision"] = json!(2);
        omitted_old_epoch["expected_uid"] = json!(25);
        omitted_old_epoch["new_uidvalidity"] = json!(702);
        assert_eq!(
            call(
                &app,
                "POST",
                &reset_path,
                Some(&fixture.owner),
                Some(omitted_old_epoch)
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        fixture
            .store
            .open(fixture.org)
            .unwrap()
            .verify_audit()
            .unwrap();
    }
}
