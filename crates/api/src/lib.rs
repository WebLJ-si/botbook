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
mod access;
mod agent_dashboard;
mod agent_effort;
mod approvals;
mod backups;
mod bridges;
mod browser;
mod budgets;
mod endpoints;
#[cfg(test)]
mod endpoints_tests;
mod proactivity;
mod task_list;
mod usage;
pub use browser::{cors_layer, setup_token};
mod catalog;
mod channels;
mod collaboration;
mod connections;
mod dashboard;
mod desktop_gateway;
mod diagnostics;
mod discord_interactions;
mod fresh_start;
mod history;
mod identity;
mod letta;
mod limits;
mod local_models;
mod mail;
mod metrics;
mod mfa;
mod node_certificates;
mod passkey;
mod plugins;
mod preferences;
mod profile_runtime;
mod profiles;
mod remote_desktop;
mod results;
mod routes;
mod sessions;
mod skills;
mod trash;
mod ui;
#[cfg(test)]
mod ui_documents_tests;
mod vaults;
mod webhooks;
pub use discord_interactions::DiscordApplicationKey;

#[derive(Clone)]
pub struct ApiState {
    pub store: Store,
    pub runtime: std::sync::Arc<botbook_drivers::runtime::CliRuntime>,
    connections: std::sync::Arc<botbook_drivers::cli_connections::CliConnections>,
    login_slots: std::sync::Arc<tokio::sync::Semaphore>,
    cli_slots: std::sync::Arc<tokio::sync::Semaphore>,
    dashboard_stream_slots: std::sync::Arc<tokio::sync::Semaphore>,
    task_stream_slots: std::sync::Arc<tokio::sync::Semaphore>,
    metrics: std::sync::Arc<metrics::ApiMetrics>,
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
            Error::Unauthorized | Error::SecondFactorRequired => StatusCode::UNAUTHORIZED,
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
        db.enqueue_from_person(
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
/// Open task event streams; each one polls the database, so the count is bounded process-wide.
const TASK_STREAM_SLOTS: usize = 128;
#[utoipa::path(get,path="/v1/orgs/{org}/tasks/{task}/events",params(("org"=Uuid,Path),("task"=Uuid,Path),("Last-Event-ID"=Option<i64>,Header)),responses((status=200,description="Durable SSE event stream",content_type="text/event-stream"),(status=401),(status=403)),security(("bearer"=[])))]
async fn task_events(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Sse<impl futures_core::Stream<Item = Result<Event, Infallible>>>, ApiError> {
    let token = bearer(&headers)?;
    let permit = state
        .task_stream_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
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
        let _permit = permit;
        let mut terminal_seen = false;
        let mut idle_ms = 200u64;
        loop {
            // Recheck authorization for each poll; an expired or revoked token closes the stream.
            let batch = db(state.store.clone(),org,token.clone(),move |db,actor|db.events(&actor,task,cursor)).await;
            match batch {
                Ok(events) => {
                    let empty=events.is_empty();
                    if empty && terminal_seen { return; }
                    if !empty { idle_ms = 200; }
                    for event in events {
                        cursor=event.id;
                        let terminal=event.kind=="completed" || event.kind=="failed";
                        yield Ok(Event::default().id(event.id.to_string()).event(&event.kind).data(event.data.replace("\r\n", "\n")));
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
                        // Back off while nothing happens so idle streams cost less.
                        tokio::time::sleep(Duration::from_millis(idle_ms)).await;
                        idle_ms = (idle_ms * 2).min(2000);
                    }
                }
                Err(_) => return,
            }
        }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
#[utoipa::path(get,path="/livez",responses((status=200,description="Unauthenticated constant process liveness")))]
async fn livez() -> (StatusCode, [(&'static str, &'static str); 1], Json<Value>) {
    (
        StatusCode::OK,
        [("cache-control", "no-store")],
        Json(json!({"status":"ok"})),
    )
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
#[utoipa::path(get,path="/metrics",params(("X-Organization-ID"=Uuid,Header)),responses((status=200,description="Bounded Prometheus text exposition",content_type="text/plain"),(status=401),(status=403)),security(("bearer"=[])))]
async fn metrics(State(state): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let token = bearer(&headers)?;
    let org = headers
        .get("x-organization-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or(Error::InvalidInput)?;
    let store = state.store.clone();
    db(state.store, org, token, move |_, actor| {
        store.require_server_owner(org, &actor)
    })
    .await?;
    let mut response = state.metrics.render().into_response();
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    Ok(response)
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
#[openapi(paths(trash::agents,trash::restore,fresh_start::fresh_start,desktop_gateway::ticket,history::agent,access::overview,access::set_agent,access::set_user,create_task,get_task,approve_task,task_events,dashboard::refresh_events,livez,health,metrics,spec,identity::login,identity::list_users,identity::create_user,identity::list_tokens,identity::create_token,identity::rotate,identity::revoke,identity::logout,mfa::begin,mfa::confirm,mfa::disable,passkey::list,passkey::remove,passkey::register_begin,passkey::register_finish,passkey::auth_begin,passkey::auth_finish,profiles::profiles,profiles::create_profile,profiles::agents,profiles::create_agent,profiles::rebind,profiles::remove,profiles::consent,routes::read,routes::update,sessions::list,sessions::create,sessions::session,sessions::messages,sessions::send,sessions::summary,sessions::context,sessions::task_context,skills::list_agent_skills,skills::set_agent_skill,skills::delete_agent_skill,skills::task_skill_snapshots,channels::list,channels::create,channels::channel,channels::rotate,channels::enable,channels::deliveries,channels::resolve,approvals::reject,backups::list,backups::create,vaults::list,vaults::create,vaults::update,vaults::remove,vaults::set_universal_skill,letta::list,letta::create,letta::update,letta::remove,letta::set_links,letta::effective,plugins::list,plugins::create,plugins::update,plugins::remove,plugins::set_links,plugins::effective,catalog::list,catalog::create,catalog::update,catalog::remove,agent_dashboard::read,agent_dashboard::write,agent_effort::list,agent_effort::set,proactivity::list,proactivity::set,browser::me,browser::login,browser::setup_status,browser::setup_initialize,profile_runtime::capabilities,profile_runtime::status,connections::start,connections::view,connections::code,connections::cancel,limits::read,limits::refresh,collaboration::charter,collaboration::set_charter,collaboration::directory,collaboration::description,collaboration::departments,collaboration::create_department,collaboration::update_department,collaboration::department_members,collaboration::delete_department,collaboration::rooms,collaboration::create_room,collaboration::members,collaboration::messages,collaboration::post_message,collaboration::policy,collaboration::set_policy,collaboration::node,collaboration::bind_node,collaboration::bridges,collaboration::create_bridge,collaboration::enable_bridge,collaboration::consent,bridges::grant,bridges::revoke,bridges::receive,bridges::inbox,bridges::review,bridges::target,bridges::prepare,bridges::outbox,bridges::retry,bridges::reconcile,bridges::send,usage::profile,usage::agent,usage::planner,usage::inefficiency,usage::pricing,usage::set_pricing,usage::upload_artifact,usage::download_artifact,budgets::organization,budgets::update_organization,budgets::agent,budgets::update_agent,budgets::organization_usage,budgets::agent_usage,endpoints::endpoint,endpoints::configure,endpoints::presets,local_models::status,local_models::runtime_status,local_models::runtime_start,local_models::runtime_stop,local_models::pull_custom,local_models::install,local_models::start,local_models::stop,mail::list,mail::create,mail::status,mail::enable,mail::disable,mail::rotate_credential,mail::reset_cursor,task_list::list,diagnostics::list,diagnostics::issue,diagnostics::grants,diagnostics::revoke,diagnostics::configure,diagnostics::target,diagnostics::ingest,preferences::read,preferences::update,results::list_schemas,results::set_schema,results::agent_schemas,results::set_agent_schemas,results::records,collaboration::questions,collaboration::create_question,collaboration::answer_question,collaboration::lead_permissions,collaboration::set_lead_permissions,collaboration::revoke_lead_permissions,collaboration::scheduled_tasks,collaboration::create_scheduled_task,collaboration::set_scheduled_task_enabled,webhooks::list,webhooks::create,webhooks::enabled,webhooks::receive,remote_desktop::nodes,remote_desktop::approve_node,remote_desktop::revoke_node,remote_desktop::desktop_containers,remote_desktop::create_desktop_container,remote_desktop::control_desktop_container,remote_desktop::sandbox_bindings,remote_desktop::set_agent_sandbox_node,remote_desktop::set_department_sandbox_node,remote_desktop::request_session,remote_desktop::approve_session,remote_desktop::revoke_session,remote_desktop::grant_control,remote_desktop::revoke_control,remote_desktop::get_session,node_certificates::enroll,node_certificates::rotate,node_certificates::revoke),components(schemas(trash::TrashedAgent,fresh_start::FreshStart,fresh_start::FreshStartDone,profiles::RemoveAgent,access::AgentAccountRules,botbook_core::access::AccessOverview,botbook_core::access::AccountRule,botbook_core::access::AccountRuleStatus,botbook_core::access::AccountBlock,botbook_core::access::UserRule,botbook_core::access::UserRuleStatus,CreateTask,Task,backups::BackupInfo,vaults::ObsidianVault,vaults::UniversalObsidianSkill,vaults::VaultsStateView,vaults::CreateVaultRequest,vaults::UpdateVaultRequest,vaults::SetUniversalSkillRequest,letta::CreateLettaServer,letta::UpdateLettaServer,letta::SetLettaLinks,botbook_core::letta::LettaServerView,botbook_core::letta::LettaLink,botbook_core::letta::LettaLinkInput,botbook_core::letta::LettaOverview,botbook_core::letta::LettaEffectiveServer,botbook_core::letta::LettaAccess,botbook_core::letta::LettaSubject,plugins::CreatePlugin,plugins::UpdatePlugin,plugins::SetPluginLinks,botbook_core::plugins::PluginView,botbook_core::plugins::PluginLink,botbook_core::plugins::PluginOverview,botbook_core::plugins::EffectivePlugin,botbook_core::plugins::PluginProvider,botbook_core::plugins::PluginSubject,catalog::UniversalCatalogItem,catalog::CreateCatalogItemRequest,catalog::UpdateCatalogItemRequest,passkey::PasskeyView,passkey::PasskeyRegisterBeginResponse,passkey::PasskeyRegisterFinishRequest,passkey::PasskeyAuthBeginRequest,passkey::PasskeyAuthBeginResponse,passkey::PasskeyAuthFinishRequest,agent_dashboard::AgentDashboardDoc,agent_effort::AgentActivitySnapshot,agent_effort::AgentEffortsView,agent_effort::SetAgentEffortRequest,botbook_core::AgentProactivity,botbook_core::SetAgentProactivity,botbook_core::ProactivityLevel,browser::BrowserIdentity,browser::BrowserActor,browser::BrowserOrganization,browser::SetupStatus,browser::WebSetupRequest,browser::WebSetupResponse,identity::CreateUser,identity::CreatedUser,identity::UserItem,profile_runtime::RuntimeCapabilities,profile_runtime::ProfileRuntime,connections::Connection,connections::SubmitCode,skills::SetSkill,botbook_core::AgentSkill,botbook_core::TaskSkillSnapshot,botbook_core::SkillTrustBoundary,botbook_core::departments::Department,collaboration::CreateDepartment,collaboration::UpdateDepartment,collaboration::SetDepartmentMembers,collaboration::DeleteDepartment,collaboration::HumanMessage,botbook_core::collaboration::CollaborationMessage,botbook_core::collaboration::CollaborationMessagePage,botbook_core::budgets::TokenBudgetPolicy,botbook_core::budgets::SevenDayTokenUsage,botbook_core::budgets::WeeklyUsagePlanner,botbook_core::budgets::WeeklyUsageWindow,botbook_core::budgets::ProfileUsagePattern,botbook_core::budgets::UsagePlannerSuggestion,botbook_core::inefficiency::InefficiencyReport,botbook_core::inefficiency::UsageOutcomeReport,botbook_core::inefficiency::AgentUsageOutcome,botbook_core::inefficiency::InefficiencySignal,usage::ArtifactUpload,usage::SetProfileTokenPricing,botbook_core::usage::ProfileTokenPricing,botbook_core::usage::TokenPriceRates,botbook_core::usage::TokenPriceSnapshot,botbook_core::AgentResultSchemaAssignment,botbook_core::ResultFieldType,botbook_core::ResultFieldDefinition,botbook_core::ResultSchemaDefinition,botbook_core::ResultSchema,botbook_core::ResultDocument,results::SetSchema,results::SetAgentSchemas,collaboration::AnswerChatQuestion,botbook_core::ChatQuestionSpec,botbook_core::ChatQuestion,botbook_core::ChatQuestionAnswer,botbook_core::ChatQuestionKind,botbook_core::ChatQuestionStatus,botbook_core::ChatQuestionPage,collaboration::SetLeadPermissions,collaboration::RevokeLeadPermissions,botbook_core::collaboration::LeadDelegationPermissions,mail::CreateMailRule,mail::EnableMailRule,mail::DisableMailRule,mail::RotateMailCredential,mail::ResetMailCursor,botbook_core::MailRuleView,botbook_core::MailTransport,botbook_core::ScheduledAgentTask,botbook_core::CreateScheduledAgentTask,botbook_core::SetScheduledAgentTaskEnabled,webhooks::CreateWebhook,webhooks::SetWebhookEnabled,webhooks::WebhookView,webhooks::WebhookAcceptedView,webhooks::WebhookPayload,botbook_core::RichMessageBlock,botbook_core::RichChartSeries,botbook_core::RichCustomElement,botbook_core::RichStatus,botbook_core::RichKeyValue,remote_desktop::ApproveNode,remote_desktop::CreateDesktopContainer,remote_desktop::DesktopContainerView,remote_desktop::DesktopContainersView,remote_desktop::SetSandboxNode,remote_desktop::SandboxBindingsView,remote_desktop::RequestSession,remote_desktop::GrantControl,remote_desktop::RevokeControl,botbook_core::remote_desktop::RemoteDesktopNode,botbook_core::remote_desktop::RemoteDesktopNodeState,botbook_core::remote_desktop::RemoteDesktopSession,botbook_core::remote_desktop::RemoteDesktopSessionState,botbook_core::remote_desktop::RemoteDesktopControlGrant,botbook_core::endpoint::LocalModelPreset,botbook_core::endpoint::LocalModelsStatus,botbook_core::endpoint::LocalModelItemStatus,local_models::StartRuntimeRequest,local_models::SystemMetricsView,local_models::OllamaRuntimeStatusView,local_models::PullProgressView,local_models::PullCustomModelRequest,botbook_core::node_certificates::ApprovedNodeCertificate,node_certificates::EnrollNodeCertificate,node_certificates::RotateNodeCertificate,node_certificates::RevokeNodeCertificate)),modifiers(&Security))]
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
    let api_metrics = std::sync::Arc::new(metrics::ApiMetrics::default());
    Router::new()
        .merge(identity::router())
        .merge(mfa::router())
        .merge(passkey::router())
        .merge(profiles::router())
        .merge(fresh_start::router())
        .merge(trash::router())
        .merge(routes::router())
        .merge(sessions::router())
        .merge(channels::router())
        .merge(approvals::router())
        .merge(backups::router())
        .merge(vaults::router())
        .merge(letta::router())
        .merge(plugins::router())
        .merge(catalog::router())
        .merge(agent_dashboard::router())
        .merge(agent_effort::router())
        .merge(proactivity::router())
        .merge(browser::router())
        .merge(profile_runtime::router())
        .merge(connections::router())
        .merge(limits::router())
        .merge(collaboration::router())
        .merge(node_certificates::router())
        .merge(bridges::router())
        .merge(usage::router())
        .merge(budgets::router())
        .merge(access::router())
        .merge(history::router())
        .merge(desktop_gateway::router())
        .merge(endpoints::router())
        .merge(local_models::router())
        .merge(mail::router())
        .merge(diagnostics::router())
        .merge(discord_interactions::router())
        .merge(preferences::router())
        .merge(results::router())
        .merge(skills::router())
        .merge(webhooks::router())
        .merge(dashboard::router())
        .merge(remote_desktop::router())
        .merge(ui::router())
        .route("/livez", get(livez))
        .route("/health", get(health))
        .route("/metrics", get(metrics))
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
            (store.clone(), api_metrics.clone()),
            diagnostics::observe,
        ))
        .with_state(ApiState {
            store,
            runtime,
            connections,
            login_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            cli_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            dashboard_stream_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(64)),
            task_stream_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(TASK_STREAM_SLOTS)),
            metrics: api_metrics,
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
        database
            .complete(claimed.id, "mock: hello\r\nworld")
            .unwrap();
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
        // A CRLF line break arrives as one line break, without an added blank line.
        assert!(data.contains("data: mock: hello\ndata: world"));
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

    #[tokio::test]
    async fn metrics_exposition_is_owner_only_bounded_and_scrapes_are_stable() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner) = store
            .bootstrap(
                "Metrics",
                "owner",
                &Secret::new("metrics owner password".into()),
            )
            .unwrap();
        std::fs::write(
            directory.path().join("organization.json"),
            serde_json::to_vec(&org).unwrap(),
        )
        .unwrap();
        let mut database = store.open(org).unwrap();
        let principal = database.authenticate(&owner).unwrap();
        let reader = database
            .create_user(
                &principal,
                "reader",
                &Secret::new("metrics reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let app = router(store);

        let unauthorized = Request::builder()
            .uri("/metrics")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(unauthorized).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let reader_request = Request::builder()
            .uri("/metrics")
            .header("authorization", format!("Bearer {}", reader.expose()))
            .header("x-organization-id", org.to_string())
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(reader_request).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );

        let unique_path = format!("/missing/{}", Uuid::new_v4());
        let not_found = Request::builder()
            .uri(&unique_path)
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(not_found).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );

        let scrape = Request::builder()
            .uri("/metrics")
            .header("authorization", format!("Bearer {}", owner.expose()))
            .header("x-organization-id", org.to_string())
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(scrape).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
        assert_eq!(
            response.headers().get("content-type").unwrap(),
            "text/plain; version=0.0.4; charset=utf-8"
        );
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        assert!(
            body.contains("botbook_http_requests_total{method=\"GET\",status_class=\"4xx\"} 1")
        );
        assert!(
            body.contains("botbook_http_requests_total{method=\"GET\",status_class=\"2xx\"} 0")
        );
        assert!(body.contains("duration_seconds_bucket{le=\"+Inf\"} 1"));
        assert!(body.contains("duration_seconds_count 1"));
        assert!(body.contains("botbook_process_uptime_seconds "));
        assert!(!body.contains(&unique_path));
        assert!(!body.contains(&org.to_string()));
        assert!(!body.contains("path="));
        assert!(!body.contains("organization="));
        assert!(!body.contains("duration_seconds_bucket{le=\"+Inf\",method="));
        assert_eq!(body.matches("botbook_http_requests_total{").count(), 48);
        assert_eq!(body.matches("duration_seconds_bucket{").count(), 12);
        assert!(openapi()["paths"]["/metrics"]["get"].is_object());
    }

    #[tokio::test]
    async fn livez_is_unauthenticated_and_returns_ok_without_touching_health() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner) = store
            .bootstrap(
                "Livez",
                "owner",
                &Secret::new("livez owner password".into()),
            )
            .unwrap();
        let app = router(store);

        let livez_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/livez")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(livez_response.status(), StatusCode::OK);
        assert_eq!(
            livez_response.headers().get("cache-control").unwrap(),
            "no-store"
        );
        let livez_body: Value =
            serde_json::from_slice(&to_bytes(livez_response.into_body(), 4096).await.unwrap())
                .unwrap();
        assert_eq!(livez_body, json!({"status":"ok"}));

        let unauthenticated_health = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauthenticated_health.status(), StatusCode::UNAUTHORIZED);

        let authenticated_health = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .header("authorization", format!("Bearer {}", owner.expose()))
                    .header("x-organization-id", org.to_string())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(authenticated_health.status(), StatusCode::OK);
        let health_body: Value = serde_json::from_slice(
            &to_bytes(authenticated_health.into_body(), 4096)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            health_body,
            json!({"status":"ok","driver":"mock","production_ready":false})
        );

        let livez_spec = &openapi()["paths"]["/livez"]["get"];
        assert!(livez_spec.is_object());
        assert!(livez_spec.get("security").is_none());
    }
}
