use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{
    EnqueueRequest, Error, Execution, Session, SessionContext, SessionMessage, Task, Uuid,
};
use serde::Deserialize;
use utoipa::ToSchema;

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
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    summary: String,
    expected_revision: i64,
}
#[derive(Deserialize)]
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
#[utoipa::path(get,path="/v1/orgs/{org}/sessions/{session}/messages",params(("org"=Uuid,Path),("session"=Uuid,Path),("before"=Option<i64>,Query)),responses((status=200,body=Vec<SessionMessage>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn messages(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Query(page): Query<Page>,
) -> Result<Json<Vec<SessionMessage>>, ApiError> {
    if page.before.is_some_and(|id| id <= 0) {
        return Err(Error::InvalidInput.into());
    }
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.messages(&actor, session, page.before)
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
        db.enqueue_request_with_deferrable(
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
        )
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
