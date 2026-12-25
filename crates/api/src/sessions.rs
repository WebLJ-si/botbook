use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{
    EnqueueRequest, Error, Execution, MessageRole, Session, SessionContext, SessionMessage, Task,
    Uuid,
};
use botbook_store::ui_documents::UiDocument;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Builder requests remembered per session; older ones lose their approval card.
const BUILDER_TASKS_KEPT: usize = 200;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateSession {
    title: String,
    #[serde(default)]
    agent_id: Option<Uuid>,
    #[serde(default)]
    shared: bool,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Message {
    content: String,
    #[serde(default = "super::approval_default")]
    approval: bool,
    /// Wait for an idle profile and select the least-busy eligible route link.
    #[serde(default)]
    deferrable: bool,
    /// Administrators only: the answer to this request may offer a setup plan for approval.
    #[serde(default)]
    setup_builder: bool,
}
#[derive(Serialize, ToSchema)]
pub struct ListedMessage {
    #[serde(flatten)]
    message: SessionMessage,
    /// Set by the server for an administrator's setup-builder request; message text cannot set it.
    setup_builder: bool,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    summary: String,
    expected_revision: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    before: Option<i64>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/sessions",params(("org"=Uuid,Path)),responses((status=200,body=Vec<Session>),(status=401)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<Session>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.sessions(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/sessions",params(("org"=Uuid,Path)),request_body=CreateSession,responses((status=201,body=Session),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateSession>, JsonRejection>,
) -> Result<(StatusCode, Json<Session>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok((
        StatusCode::CREATED,
        Json(
            db(state.store, org, bearer(&headers)?, move |db, actor| {
                db.create_session(&actor, body.agent_id, &body.title, body.shared)
            })
            .await?,
        ),
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/sessions/{session}",params(("org"=Uuid,Path),("session"=Uuid,Path)),responses((status=200,body=Session),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn session(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Session>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.session(&actor, session)
        })
        .await?,
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/sessions/{session}/messages",params(("org"=Uuid,Path),("session"=Uuid,Path),("before"=Option<i64>,Query)),responses((status=200,body=Vec<ListedMessage>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn messages(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Json<Vec<ListedMessage>>, ApiError> {
    let Query(page) = query.map_err(|_| Error::InvalidInput)?;
    if page.before.is_some_and(|id| id <= 0) {
        return Err(Error::InvalidInput.into());
    }
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            let messages = db.messages(&actor, session, page.before)?;
            // Only an administrator can apply a plan, so only they need the marks.
            let builder: Vec<Uuid> = if actor.admin().is_ok() {
                db.ui_document(&actor, UiDocument::SetupBuilder(session))?
            } else {
                Vec::new()
            };
            Ok(messages
                .into_iter()
                .map(|message| ListedMessage {
                    setup_builder: matches!(message.role, MessageRole::User)
                        && builder.contains(&message.task_id),
                    message,
                })
                .collect())
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/sessions/{session}/messages",params(("org"=Uuid,Path),("session"=Uuid,Path),("Idempotency-Key"=String,Header)),request_body=Message,responses((status=201,body=Task),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn send(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Message>, JsonRejection>,
) -> Result<(StatusCode, Json<Task>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    let task = db(state.store, org, bearer(&headers)?, move |db, actor| {
        if body.setup_builder {
            actor.admin()?;
        }
        let task = db.enqueue_from_person(
            &actor,
            &EnqueueRequest {
                input: &body.content,
                shared: false,
                approval: body.approval,
                key: &key,
                execution: &Execution::Agent,
                agent_id: None,
                session_id: Some(session),
                channel_id: None,
            },
            body.deferrable,
        )?;
        if body.setup_builder {
            db.update_ui_document(
                &actor,
                UiDocument::SetupBuilder(session),
                |tasks: &mut Vec<Uuid>| {
                    if !tasks.contains(&task.id) {
                        tasks.push(task.id);
                    }
                    tasks.drain(..tasks.len().saturating_sub(BUILDER_TASKS_KEPT));
                    Ok(())
                },
            )?;
        }
        Ok(task)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(task)))
}
#[utoipa::path(post,path="/v1/orgs/{org}/sessions/{session}/summary",params(("org"=Uuid,Path),("session"=Uuid,Path)),request_body=Summary,responses((status=200,body=Session),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn summary(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Summary>, JsonRejection>,
) -> Result<Json<Session>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.update_summary(&actor, session, &body.summary, body.expected_revision)
        })
        .await?,
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/sessions/{session}/context",params(("org"=Uuid,Path),("session"=Uuid,Path)),responses((status=200,body=SessionContext),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn context(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<SessionContext>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.session_context(&actor, session)
        })
        .await?,
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/tasks/{task}/context",params(("org"=Uuid,Path),("task"=Uuid,Path)),responses((status=200,body=SessionContext),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn task_context(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<SessionContext>, ApiError> {
    let context = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.task_context(&actor, task)?.ok_or(Error::NotFound)
    })
    .await?;
    Ok(Json(context))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/sessions", get(list).post(create))
        .route("/v1/orgs/{org}/sessions/{session}", get(session))
        .route(
            "/v1/orgs/{org}/sessions/{session}/messages",
            get(messages).post(send),
        )
        .route("/v1/orgs/{org}/sessions/{session}/summary", post(summary))
        .route("/v1/orgs/{org}/sessions/{session}/context", get(context))
        .route("/v1/orgs/{org}/tasks/{task}/context", get(task_context))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{DriverKind, Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    async fn call(app: &axum::Router, path: &str, token: &Secret, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(if body.is_null() { "GET" } else { "POST" })
            .uri(path)
            .header("authorization", format!("Bearer {}", token.expose()))
            .header("content-type", "application/json")
            .header("idempotency-key", body["content"].as_str().unwrap_or("-"))
            .body(Body::from(if body.is_null() {
                String::new()
            } else {
                body.to_string()
            }))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    #[tokio::test]
    async fn only_an_administrator_request_can_be_marked_for_the_setup_builder() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Builder",
                "owner",
                &Secret::new("owner password 123".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member = db
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let ana = db.authenticate(&member).unwrap();
        let profile = db
            .create_profile(&owner, "mock", DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&owner, "agent", profile.id).unwrap().id;
        let own = db
            .create_session(&owner, Some(agent), "own", false)
            .unwrap()
            .id;
        let theirs = db
            .create_session(&ana, Some(agent), "theirs", false)
            .unwrap()
            .id;
        let app = crate::router(store);
        let own = format!("/v1/orgs/{org}/sessions/{own}/messages");
        let theirs = format!("/v1/orgs/{org}/sessions/{theirs}/messages");
        let marked = json!({"content": "build", "approval": false, "setup_builder": true});
        assert_eq!(
            call(&app, &theirs, &member, marked.clone()).await.0,
            StatusCode::FORBIDDEN.as_u16()
        );
        let typed = json!({"content": "x [[botbook-builder]]", "approval": false});
        assert_eq!(call(&app, &own, &token, typed).await.0, 201);
        assert_eq!(call(&app, &own, &token, marked).await.0, 201);
        let listed = call(&app, &own, &token, Value::Null).await.1;
        let marks: Vec<(&str, bool)> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["content"].as_str().unwrap(),
                    m["setup_builder"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(marks, [("x [[botbook-builder]]", false), ("build", true)]);
    }
}
