//! Authenticated organization REST/SSE API. All SQLite operations run off the async executor.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post},
};
use botbook_core::{EnqueueRequest, Error, Execution, Principal, Secret, Task, Uuid};
use botbook_store::{OrgStore, Store};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{convert::Infallible, time::Duration};
use utoipa::{OpenApi, ToSchema};
mod approvals;
mod bridges;
mod browser;
mod budgets;
mod endpoints;
#[cfg(test)]
mod endpoints_tests;
mod task_list;
mod usage;
pub use browser::cors_layer;
mod channels;
mod collaboration;
mod connections;
mod diagnostics;
mod discord_interactions;
mod identity;
mod mfa;
mod node_certificates;
mod preferences;
mod profile_runtime;
mod profiles;
mod remote_desktop;
mod results;
mod routes;
mod sessions;
pub use discord_interactions::DiscordApplicationKey;

#[derive(Clone)]
pub struct ApiState {
    pub store: Store,
    pub runtime: std::sync::Arc<botbook_drivers::runtime::CliRuntime>,
    connections: std::sync::Arc<botbook_drivers::cli_connections::CliConnections>,
    login_slots: std::sync::Arc<tokio::sync::Semaphore>,
    cli_slots: std::sync::Arc<tokio::sync::Semaphore>,
    discord_application_key: Option<DiscordApplicationKey>,
}
pub struct ApiError(Error);
impl From<Error> for ApiError {
    fn from(value: Error) -> Self {
        Self(value)
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            Error::Unauthorized => StatusCode::UNAUTHORIZED,
            Error::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Error::Forbidden => StatusCode::FORBIDDEN,
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Conflict | Error::ProfileBusy | Error::QuotaExhausted => StatusCode::CONFLICT,
            Error::InvalidInput => StatusCode::BAD_REQUEST,
            Error::SubscriptionRequired | Error::ProviderLoginRequired => StatusCode::CONFLICT,
            Error::MigrationCompatibility
            | Error::DriverUnavailable
            | Error::ChannelUnavailable
            | Error::ServiceStopping
            | Error::SandboxUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let error_key = botbook_core::diagnostics::DiagnosticError::from(&self.0);
        let mut response = (
            status,
            [("cache-control", "no-store")],
            Json(json!({"error":self.0.to_string()})),
        )
            .into_response();
        response.extensions_mut().insert(error_key);
        response
    }
}
fn bearer(headers: &HeaderMap) -> Result<Secret, ApiError> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| !v.is_empty() && v.len() <= 256)
        .ok_or(Error::Unauthorized)?;
    Ok(Secret::new(token.to_owned()))
}
async fn db<T: Send + 'static>(
    store: Store,
    org: Uuid,
    token: Secret,
    operation: impl FnOnce(&mut OrgStore, Principal) -> botbook_core::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    let reservation = store.api_operation()?;
    tokio::task::spawn_blocking(move || {
        let _reservation = reservation;
        let mut db = store.open(org)?;
        let actor = db.authenticate(&token)?;
        operation(&mut db, actor)
    })
    .await
    .map_err(|_| ApiError(Error::Storage))?
    .map_err(Into::into)
}

#[cfg(test)]
mod shutdown_tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn cancelled_handler_remains_tracked_until_blocking_write_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
            .unwrap();
        let started = Arc::new(tokio::sync::Notify::new());
        let notify = started.clone();
        let (release, wait) = std::sync::mpsc::channel();
        let work_store = store.clone();
        let work = tokio::spawn(async move {
            db(work_store, org, token, move |database, actor| {
                notify.notify_one();
                wait.recv().map_err(|_| Error::Storage)?;
                database.create_session(&actor, None, "Issued before shutdown", false)
            })
            .await
            .is_ok()
        });
        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        work.abort();
        let _ = work.await;
        store.close_api().unwrap();
        assert_eq!(store.pending_api_operations().unwrap(), 1);
        assert!(matches!(store.api_operation(), Err(Error::ServiceStopping)));
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while store.pending_api_operations().unwrap() != 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(store.open(org).unwrap().verify_audit().unwrap(), 2);
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTask {
    /// Untrusted task data, never evaluated by the server as commands.
    input: String,
    /// Sharing requires an administrative token and role.
    #[serde(default)]
    shared: bool,
    #[serde(default = "approval_default")]
    approval: bool,
    #[serde(default)]
    execution: Execution,
    #[serde(default)]
    agent_id: Option<Uuid>,
    /// Wait for an idle profile and select the least-busy eligible route link.
    #[serde(default)]
    deferrable: bool,
}
fn approval_default() -> bool {
    true
}

#[utoipa::path(post,path="/v1/orgs/{org}/tasks",params(("org"=Uuid,Path),("Idempotency-Key"=String,Header)),request_body=CreateTask,responses((status=201,body=Task),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
async fn create_task(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateTask>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<Task>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let token = bearer(&headers)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    let task = db(state.store, org, token, move |db, actor| {
        db.enqueue_request_with_deferrable(
            &actor,
            &EnqueueRequest {
                input: &body.input,
                shared: body.shared,
                approval: body.approval,
                key: &key,
                execution: &body.execution,
                agent_id: body.agent_id,
                session_id: None,
                channel_id: None,
            },
            body.deferrable,
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(task)))
}
#[utoipa::path(get,path="/v1/orgs/{org}/tasks/{task}",params(("org"=Uuid,Path),("task"=Uuid,Path)),responses((status=200,body=Task),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn get_task(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Task>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.task(&actor, task)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/tasks/{task}/approve",params(("org"=Uuid,Path),("task"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
async fn approve_task(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.approve(&actor, task)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[utoipa::path(get,path="/v1/orgs/{org}/tasks/{task}/events",params(("org"=Uuid,Path),("task"=Uuid,Path),("Last-Event-ID"=Option<i64>,Header)),responses((status=200,description="Durable SSE event stream",content_type="text/event-stream"),(status=401),(status=403)),security(("bearer"=[])))]
async fn task_events(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Sse<impl futures_core::Stream<Item = Result<Event, Infallible>>>, ApiError> {
    let token = bearer(&headers)?;
    let mut cursor = headers
        .get("last-event-id")
        .map(|v| {
            v.to_str()
                .ok()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v >= 0)
                .ok_or(Error::InvalidInput)
        })
        .transpose()?
        .unwrap_or(0);
    db(state.store.clone(), org, token.clone(), move |db, actor| {
        db.task(&actor, task)
    })
    .await?;
    let stream = async_stream::stream! {
        let mut terminal_seen = false;
        loop {
            // Recheck authorization for each poll; an expired or revoked token closes the stream.
            let batch = db(state.store.clone(),org,token.clone(),move |db,actor|db.events(&actor,task,cursor)).await;
            match batch {
                Ok(events) => {
                    let empty=events.is_empty();
                    if empty && terminal_seen { return; }
                    for event in events {
                        cursor=event.id;
                        let terminal=event.kind=="completed" || event.kind=="failed";
                        yield Ok(Event::default().id(event.id.to_string()).event(&event.kind).data(event.data));
                        if terminal { return; }
                    }
                    if empty {
                        let task_state = db(state.store.clone(),org,token.clone(),move |db,actor|db.task(&actor,task)).await;
                        match task_state {
                            Ok(task) if task.state=="completed" || task.state=="failed" => {
                                // Completion may race the empty event read: fetch once more before closing.
                                terminal_seen = true;
                                continue;
                            }
                            Ok(_) => {},
                            Err(_) => return,
                        }
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
                Err(_) => return,
            }
        }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
#[utoipa::path(get,path="/health",params(("X-Organization-ID"=Uuid,Header)),responses((status=200),(status=401),(status=403)),security(("bearer"=[])))]
async fn health(
    State(state): State<ApiState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let token = bearer(&headers)?;
    let org = headers
        .get("x-organization-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or(Error::InvalidInput)?;
    db(state.store, org, token, |_, actor| actor.read(false)).await?;
    Ok(Json(
        json!({"status":"ok","driver":"mock","production_ready":false}),
    ))
}
#[utoipa::path(get,path="/v1/orgs/{org}/openapi.json",params(("org"=Uuid,Path)),responses((status=200),(status=401),(status=403)),security(("bearer"=[])))]
async fn spec(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    Ok(Json(openapi()))
}
#[derive(OpenApi)]
#[openapi(paths(create_task,get_task,approve_task,task_events,health,spec,identity::login,identity::list_tokens,identity::create_token,identity::rotate,identity::revoke,identity::logout,mfa::begin,mfa::confirm,mfa::disable,profiles::profiles,profiles::create_profile,profiles::agents,profiles::create_agent,profiles::rebind,profiles::consent,routes::read,routes::update,sessions::list,sessions::create,sessions::session,sessions::messages,sessions::send,sessions::summary,sessions::context,sessions::task_context,channels::list,channels::create,channels::channel,channels::rotate,channels::enable,channels::deliveries,channels::resolve,approvals::reject,browser::me,browser::login,profile_runtime::capabilities,profile_runtime::status,connections::start,connections::view,connections::code,connections::cancel,collaboration::charter,collaboration::set_charter,collaboration::directory,collaboration::description,collaboration::departments,collaboration::create_department,collaboration::update_department,collaboration::department_members,collaboration::delete_department,collaboration::rooms,collaboration::create_room,collaboration::members,collaboration::messages,collaboration::post_message,collaboration::policy,collaboration::set_policy,collaboration::node,collaboration::bind_node,collaboration::bridges,collaboration::create_bridge,collaboration::enable_bridge,collaboration::consent,bridges::grant,bridges::revoke,bridges::receive,bridges::inbox,bridges::review,bridges::target,bridges::prepare,bridges::outbox,bridges::retry,bridges::reconcile,bridges::send,usage::profile,usage::agent,usage::planner,usage::inefficiency,usage::pricing,usage::set_pricing,usage::upload_artifact,usage::download_artifact,budgets::organization,budgets::update_organization,budgets::agent,budgets::update_agent,budgets::organization_usage,budgets::agent_usage,endpoints::endpoint,endpoints::configure,task_list::list,diagnostics::list,diagnostics::issue,diagnostics::grants,diagnostics::revoke,diagnostics::configure,diagnostics::target,diagnostics::ingest,preferences::read,preferences::update,results::list_schemas,results::set_schema,results::agent_schemas,results::set_agent_schemas,results::records,collaboration::questions,collaboration::create_question,collaboration::answer_question,collaboration::lead_permissions,collaboration::set_lead_permissions,collaboration::revoke_lead_permissions,remote_desktop::nodes,remote_desktop::approve_node,remote_desktop::revoke_node,remote_desktop::request_session,remote_desktop::approve_session,remote_desktop::revoke_session,remote_desktop::grant_control,remote_desktop::revoke_control,remote_desktop::get_session,node_certificates::enroll,node_certificates::rotate,node_certificates::revoke),components(schemas(CreateTask,Task,browser::BrowserIdentity,browser::BrowserActor,browser::BrowserOrganization,profile_runtime::RuntimeCapabilities,profile_runtime::ProfileRuntime,connections::Connection,connections::SubmitCode,botbook_core::departments::Department,collaboration::CreateDepartment,collaboration::UpdateDepartment,collaboration::SetDepartmentMembers,collaboration::DeleteDepartment,collaboration::HumanMessage,botbook_core::collaboration::CollaborationMessage,botbook_core::collaboration::CollaborationMessagePage,botbook_core::budgets::TokenBudgetPolicy,botbook_core::budgets::SevenDayTokenUsage,botbook_core::budgets::WeeklyUsagePlanner,botbook_core::budgets::WeeklyUsageWindow,botbook_core::budgets::ProfileUsagePattern,botbook_core::budgets::UsagePlannerSuggestion,botbook_core::inefficiency::InefficiencyReport,botbook_core::inefficiency::InefficiencySignal,usage::ArtifactUpload,usage::SetProfileTokenPricing,botbook_core::usage::ProfileTokenPricing,botbook_core::usage::TokenPriceRates,botbook_core::usage::TokenPriceSnapshot,botbook_core::AgentResultSchemaAssignment,botbook_core::ResultFieldType,botbook_core::ResultFieldDefinition,botbook_core::ResultSchemaDefinition,botbook_core::ResultSchema,botbook_core::ResultDocument,results::SetSchema,results::SetAgentSchemas,collaboration::AnswerChatQuestion,botbook_core::ChatQuestionSpec,botbook_core::ChatQuestion,botbook_core::ChatQuestionAnswer,botbook_core::ChatQuestionKind,botbook_core::ChatQuestionStatus,botbook_core::ChatQuestionPage,collaboration::SetLeadPermissions,collaboration::RevokeLeadPermissions,botbook_core::collaboration::LeadDelegationPermissions,botbook_core::RichMessageBlock,botbook_core::RichChartSeries,botbook_core::RichCustomElement,botbook_core::RichStatus,botbook_core::RichKeyValue,remote_desktop::ApproveNode,remote_desktop::RequestSession,remote_desktop::GrantControl,remote_desktop::RevokeControl,botbook_core::remote_desktop::RemoteDesktopNode,botbook_core::remote_desktop::RemoteDesktopNodeState,botbook_core::remote_desktop::RemoteDesktopSession,botbook_core::remote_desktop::RemoteDesktopSessionState,botbook_core::remote_desktop::RemoteDesktopControlGrant,botbook_core::node_certificates::ApprovedNodeCertificate,node_certificates::EnrollNodeCertificate,node_certificates::RotateNodeCertificate,node_certificates::RevokeNodeCertificate)),modifiers(&Security))]
struct ApiDoc;
struct Security;
impl utoipa::Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearer",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
        }
    }
}
pub fn openapi() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap_or(Value::Null)
}
pub fn router(store: Store) -> Router {
    router_with_runtime(
        store,
        std::sync::Arc::new(botbook_drivers::runtime::CliRuntime::disabled()),
    )
}
pub fn router_with_runtime(
    store: Store,
    runtime: std::sync::Arc<botbook_drivers::runtime::CliRuntime>,
) -> Router {
    router_with_services(
        store,
        runtime,
        std::sync::Arc::new(botbook_drivers::cli_connections::CliConnections::new()),
    )
}
pub fn router_with_services(
    store: Store,
    runtime: std::sync::Arc<botbook_drivers::runtime::CliRuntime>,
    connections: std::sync::Arc<botbook_drivers::cli_connections::CliConnections>,
) -> Router {
    router_with_services_and_discord_key(store, runtime, connections, None)
}
pub fn router_with_services_and_discord_key(
    store: Store,
    runtime: std::sync::Arc<botbook_drivers::runtime::CliRuntime>,
    connections: std::sync::Arc<botbook_drivers::cli_connections::CliConnections>,
    discord_application_key: Option<DiscordApplicationKey>,
) -> Router {
    Router::new()
        .merge(identity::router())
        .merge(mfa::router())
        .merge(profiles::router())
        .merge(routes::router())
        .merge(sessions::router())
        .merge(channels::router())
        .merge(approvals::router())
        .merge(browser::router())
        .merge(profile_runtime::router())
        .merge(connections::router())
        .merge(collaboration::router())
        .merge(node_certificates::router())
        .merge(bridges::router())
        .merge(usage::router())
        .merge(budgets::router())
        .merge(endpoints::router())
        .merge(diagnostics::router())
        .merge(discord_interactions::router())
        .merge(preferences::router())
        .merge(results::router())
        .merge(remote_desktop::router())
        .route("/health", get(health))
        .route("/v1/orgs/{org}/openapi.json", get(spec))
        .route(
            "/v1/orgs/{org}/tasks",
            get(task_list::list).post(create_task),
        )
        .route("/v1/orgs/{org}/tasks/{task}", get(get_task))
        .route("/v1/orgs/{org}/tasks/{task}/approve", post(approve_task))
        .route("/v1/orgs/{org}/tasks/{task}/events", get(task_events))
        .layer(DefaultBodyLimit::max(40 * 1024))
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(
            diagnostics::panic_response,
        ))
        .layer(axum::middleware::from_fn_with_state(
            store.clone(),
            diagnostics::observe,
        ))
        .with_state(ApiState {
            store,
            runtime,
            connections,
            login_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            cli_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            discord_application_key,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope};
    use tower::ServiceExt;
    #[tokio::test]
    async fn api_enforces_auth_roles_idempotency_and_sse_replay() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner) = store
            .bootstrap("Test", "owner", &Secret::new("test owner password".into()))
            .unwrap();
        let mut database = store.open(org).unwrap();
        let principal = database.authenticate(&owner).unwrap();
        let reader = database
            .create_user(
                &principal,
                "reader",
                &Secret::new("reader test password".into()),
                Role::Reader,
                Scope::Write,
            )
            .unwrap();
        let guest = database
            .create_user(
                &principal,
                "guest",
                &Secret::new("guest test password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let router = router(store);
        let unauthorized_health = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router
                .clone()
                .oneshot(unauthorized_health)
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let health = Request::builder()
            .uri("/health")
            .header("authorization", format!("Bearer {}", owner.expose()))
            .header("x-organization-id", org.to_string())
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router.clone().oneshot(health).await.unwrap().status(),
            StatusCode::OK
        );
        let path = format!("/v1/orgs/{org}/tasks");
        let request = |token: &str, input: &str| {
            Request::builder()
                .method("POST")
                .uri(&path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .header("idempotency-key", "one")
                .body(Body::from(input.to_owned()))
                .unwrap()
        };
        let payload = r#"{"input":"hello","approval":false}"#;
        assert_eq!(
            router
                .clone()
                .oneshot(request("invalid", payload))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            router
                .clone()
                .oneshot(request(reader.expose(), payload))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = router
            .clone()
            .oneshot(request(owner.expose(), payload))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let task: Task =
            serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
        let duplicate = router
            .clone()
            .oneshot(request(owner.expose(), payload))
            .await
            .unwrap();
        let repeated: Task =
            serde_json::from_slice(&to_bytes(duplicate.into_body(), 65536).await.unwrap()).unwrap();
        assert_eq!(repeated.id, task.id);
        assert_eq!(
            router
                .clone()
                .oneshot(request(
                    owner.expose(),
                    r#"{"input":"changed","approval":false}"#
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let claimed = database.claim().unwrap().unwrap();
        database.complete(claimed.id, "mock: hello").unwrap();
        let event_path = format!("{path}/{}/events", task.id);
        let event_request = |token: &str| {
            Request::builder()
                .uri(&event_path)
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            router
                .clone()
                .oneshot(event_request(guest.expose()))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = router
            .clone()
            .oneshot(event_request(owner.expose()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let data = String::from_utf8(
            to_bytes(response.into_body(), 65536)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(data.contains("event: answer"));
        assert!(data.contains("data: mock: hello"));
        let cursor = database.events(&principal, task.id, 0).unwrap()[0].id;
        let replay = Request::builder()
            .uri(&event_path)
            .header("authorization", format!("Bearer {}", owner.expose()))
            .header("last-event-id", cursor.to_string())
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(replay).await.unwrap();
        let replay = String::from_utf8(
            to_bytes(response.into_body(), 65536)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!replay.contains("event: queued"));
        assert!(replay.contains("data: mock: hello"));
        let invalid = Request::builder()
            .uri(&event_path)
            .header("authorization", format!("Bearer {}", owner.expose()))
            .header("last-event-id", "-1")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router.clone().oneshot(invalid).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );

        assert!(database.verify_audit().is_ok());
        assert!(openapi()["paths"]["/v1/orgs/{org}/tasks"]["post"]["security"].is_array());
    }
}
