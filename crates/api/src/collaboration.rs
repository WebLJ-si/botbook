//! Authenticated organization-local collaboration. This API accepts human authors only.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::RichMessageBlock;
use botbook_core::departments::Department;
use botbook_core::{ChatQuestion, ChatQuestionAnswer, ChatQuestionPage, ChatQuestionSpec};
use botbook_core::{CreateScheduledAgentTask, ScheduledAgentTask, SetScheduledAgentTaskEnabled};
use botbook_core::{Error, Uuid, collaboration::*};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCharter {
    purpose: String,
    instructions: String,
    expected_revision: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Directory {
    agents: Vec<AgentDirectoryEntry>,
    truncated: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetDescription {
    description: String,
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDepartment {
    name: String,
    description: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDepartment {
    name: String,
    description: String,
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetDepartmentMembers {
    agents: Vec<Uuid>,
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteDepartment {
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetLeadPermissions {
    allow_create: bool,
    allow_remove: bool,
    allow_call: bool,
    max_children: u8,
    revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RevokeLeadPermissions {
    revision: i64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/scheduled-agent-tasks",params(("org"=Uuid,Path)),responses((status=200,body=Vec<ScheduledAgentTask>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn scheduled_tasks(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<ScheduledAgentTask>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.scheduled_agent_tasks(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/scheduled-agent-tasks",params(("org"=Uuid,Path)),request_body=CreateScheduledAgentTask,responses((status=201,body=ScheduledAgentTask),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn create_scheduled_task(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateScheduledAgentTask>, JsonRejection>,
) -> Result<(StatusCode, Json<ScheduledAgentTask>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let value = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_scheduled_agent_task(&actor, &body)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(value)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/scheduled-agent-tasks/{schedule}/enabled",params(("org"=Uuid,Path),("schedule"=Uuid,Path)),request_body=SetScheduledAgentTaskEnabled,responses((status=200,body=ScheduledAgentTask),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn set_scheduled_task_enabled(
    State(state): State<ApiState>,
    Path((org, schedule)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetScheduledAgentTaskEnabled>, JsonRejection>,
) -> Result<Json<ScheduledAgentTask>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_scheduled_agent_task_enabled(&actor, schedule, body)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/delegation",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=botbook_core::collaboration::LeadDelegationPermissions),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn lead_permissions(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<LeadDelegationPermissions>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.lead_delegation_permissions(&actor, agent)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/delegation",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetLeadPermissions,responses((status=200,body=botbook_core::collaboration::LeadDelegationPermissions),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn set_lead_permissions(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetLeadPermissions>, JsonRejection>,
) -> Result<Json<LeadDelegationPermissions>, ApiError> {
    let body = body.map_err(|_| Error::InvalidInput)?.0;
    let value = LeadDelegationPermissions {
        lead_agent_id: agent,
        allow_create: body.allow_create,
        allow_remove: body.allow_remove,
        allow_call: body.allow_call,
        max_children: body.max_children,
        revision: body.revision,
    };
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_lead_delegation_permissions(&actor, &value)
        })
        .await?,
    ))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/agents/{agent}/delegation",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=RevokeLeadPermissions,responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn revoke_lead_permissions(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RevokeLeadPermissions>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let revision = body.map_err(|_| Error::InvalidInput)?.0.revision;
    let value = LeadDelegationPermissions {
        lead_agent_id: agent,
        allow_create: false,
        allow_remove: false,
        allow_call: false,
        max_children: 0,
        revision,
    };
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_lead_delegation_permissions(&actor, &value)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/departments",params(("org"=Uuid,Path)),responses((status=200,body=Vec<Department>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn departments(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<Department>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.departments(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/departments",params(("org"=Uuid,Path),("Idempotency-Key"=String,Header)),request_body=CreateDepartment,responses((status=201,body=Department),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_department(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateDepartment>, JsonRejection>,
) -> Result<(StatusCode, Json<Department>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    let department = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_department(&actor, &key, &body.name, &body.description)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(department)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/departments/{department}",params(("org"=Uuid,Path),("department"=Uuid,Path)),request_body=UpdateDepartment,responses((status=200,body=Department),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn update_department(
    State(state): State<ApiState>,
    Path((org, department)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdateDepartment>, JsonRejection>,
) -> Result<Json<Department>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.update_department(
                &actor,
                department,
                &body.name,
                &body.description,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/departments/{department}/members",params(("org"=Uuid,Path),("department"=Uuid,Path)),request_body=SetDepartmentMembers,responses((status=200,body=Department),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn department_members(
    State(state): State<ApiState>,
    Path((org, department)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetDepartmentMembers>, JsonRejection>,
) -> Result<Json<Department>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_department_members(&actor, department, &body.agents, body.expected_revision)
        })
        .await?,
    ))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/departments/{department}",params(("org"=Uuid,Path),("department"=Uuid,Path)),request_body=DeleteDepartment,responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn delete_department(
    State(state): State<ApiState>,
    Path((org, department)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<DeleteDepartment>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.delete_department(&actor, department, body.expected_revision)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateGroup {
    name: String,
    members: Vec<Uuid>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetMembers {
    members: Vec<Uuid>,
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HumanMessage {
    content: String,
    #[serde(default)]
    reply_to: Option<Uuid>,
    #[serde(default)]
    blocks: Vec<RichMessageBlock>,
}

fn page_limit() -> u16 {
    50
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    before: Option<i64>,
    #[serde(default = "page_limit")]
    limit: u16,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AnswerChatQuestion {
    answer: ChatQuestionAnswer,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetPolicy {
    enabled: bool,
    interval_seconds: u32,
    min_budget_percent: u8,
    max_turns: u8,
    cooldown_seconds: u32,
    #[serde(default = "default_hourly_tasks")]
    max_tasks_per_hour: u16,
    #[serde(default)]
    allow_unknown_subscription_quota: bool,
    expected_revision: i64,
}
fn default_hourly_tasks() -> u16 {
    16
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentConsent {
    enabled: bool,
}
#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/collaboration-consent",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=AgentConsent,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn consent(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<AgentConsent>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_agent_collaboration_consent(&actor, agent, body.enabled)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BindNode {
    node_id: Uuid,
    label: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBridge {
    destination_organization_id: Uuid,
    destination_node_id: Uuid,
    capabilities: Vec<BridgeCapability>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EnableBridge {
    enabled: bool,
    expected_revision: i64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/charter",params(("org"=Uuid,Path)),responses((status=200,body=OrganizationCharter),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn charter(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<OrganizationCharter>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.org_charter(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/charter",params(("org"=Uuid,Path)),request_body=SetCharter,responses((status=200,body=OrganizationCharter),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn set_charter(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<SetCharter>, JsonRejection>,
) -> Result<Json<OrganizationCharter>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_org_charter(
                &actor,
                &body.purpose,
                &body.instructions,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/agent-directory",params(("org"=Uuid,Path)),responses((status=200,body=Directory),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn directory(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Directory>, ApiError> {
    let (agents, truncated) = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.agent_directory(&actor)
    })
    .await?;
    Ok(Json(Directory { agents, truncated }))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/description",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetDescription,responses((status=200,body=AgentDirectoryEntry),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn description(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetDescription>, JsonRejection>,
) -> Result<Json<AgentDirectoryEntry>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_agent_description(&actor, agent, &body.description, body.expected_revision)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/collaboration/rooms",params(("org"=Uuid,Path)),responses((status=200,body=Vec<CollaborationRoom>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn rooms(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<CollaborationRoom>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.collaboration_rooms(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/collaboration/rooms",params(("org"=Uuid,Path)),request_body=CreateGroup,responses((status=201,body=CollaborationRoom),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn create_room(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateGroup>, JsonRejection>,
) -> Result<(StatusCode, Json<CollaborationRoom>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let room = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_group_room(&actor, &body.name, &body.members)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(room)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/collaboration/rooms/{room}/members",params(("org"=Uuid,Path),("room"=Uuid,Path)),request_body=SetMembers,responses((status=200,body=CollaborationRoom),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn members(
    State(state): State<ApiState>,
    Path((org, room)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetMembers>, JsonRejection>,
) -> Result<Json<CollaborationRoom>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_group_members(&actor, room, &body.members, body.expected_revision)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/collaboration/rooms/{room}/messages",params(("org"=Uuid,Path),("room"=Uuid,Path),("before"=Option<i64>,Query),("limit"=Option<u16>,Query)),responses((status=200,body=CollaborationMessagePage),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn messages(
    State(state): State<ApiState>,
    Path((org, room)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Json<CollaborationMessagePage>, ApiError> {
    let Query(page) = query.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.room_messages(&actor, room, page.before, page.limit)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/collaboration/rooms/{room}/messages",params(("org"=Uuid,Path),("room"=Uuid,Path),("Idempotency-Key"=String,Header)),request_body=HumanMessage,responses((status=201,body=CollaborationMessage),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn post_message(
    State(state): State<ApiState>,
    Path((org, room)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<HumanMessage>, JsonRejection>,
) -> Result<(StatusCode, Json<CollaborationMessage>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    let message = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.post_human_message_with_blocks(
            &actor,
            room,
            &key,
            &body.content,
            &body.blocks,
            body.reply_to,
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(message)))
}

#[utoipa::path(get,path="/v1/orgs/{org}/collaboration/rooms/{room}/questions",params(("org"=Uuid,Path),("room"=Uuid,Path),("before"=Option<i64>,Query),("limit"=Option<u16>,Query)),responses((status=200,body=ChatQuestionPage),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn questions(
    State(state): State<ApiState>,
    Path((org, room)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Json<ChatQuestionPage>, ApiError> {
    let Query(page) = query.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.chat_questions(&actor, room, page.before, page.limit)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/collaboration/rooms/{room}/questions",params(("org"=Uuid,Path),("room"=Uuid,Path),("Idempotency-Key"=String,Header)),request_body=ChatQuestionSpec,responses((status=201,body=ChatQuestion),(status=400),(status=401),(status=403),(status=404),(status=409),(status=429)),security(("bearer"=[])))]
pub(super) async fn create_question(
    State(state): State<ApiState>,
    Path((org, room)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<ChatQuestionSpec>, JsonRejection>,
) -> Result<(StatusCode, Json<ChatQuestion>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    let value = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_chat_question(&actor, room, &key, &body)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(value)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/collaboration/questions/{question}/answer",params(("org"=Uuid,Path),("question"=Uuid,Path),("Idempotency-Key"=String,Header)),request_body=AnswerChatQuestion,responses((status=200,body=ChatQuestion),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn answer_question(
    State(state): State<ApiState>,
    Path((org, question)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<AnswerChatQuestion>, JsonRejection>,
) -> Result<Json<ChatQuestion>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .ok_or(Error::InvalidInput)?
        .to_owned();
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.answer_chat_question(&actor, question, &key, body.answer)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/collaboration/proactive-policy",params(("org"=Uuid,Path)),responses((status=200,body=ProactiveCollaborationPolicy),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn policy(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<ProactiveCollaborationPolicy>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.proactive_collaboration_policy(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/collaboration/proactive-policy",params(("org"=Uuid,Path)),request_body=SetPolicy,responses((status=200,body=ProactiveCollaborationPolicy),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn set_policy(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<SetPolicy>, JsonRejection>,
) -> Result<Json<ProactiveCollaborationPolicy>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let policy = ProactiveCollaborationPolicy {
        enabled: body.enabled,
        interval_seconds: body.interval_seconds,
        min_budget_percent: body.min_budget_percent,
        max_turns: body.max_turns,
        cooldown_seconds: body.cooldown_seconds,
        max_tasks_per_hour: body.max_tasks_per_hour,
        allow_unknown_subscription_quota: body.allow_unknown_subscription_quota,
        revision: body.expected_revision,
    };
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_proactive_collaboration_policy(&actor, &policy)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/node",params(("org"=Uuid,Path)),responses((status=200,body=Option<OrganizationNodeBinding>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn node(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Option<OrganizationNodeBinding>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.organization_node(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/node",params(("org"=Uuid,Path)),request_body=BindNode,responses((status=200,body=OrganizationNodeBinding),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn bind_node(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<BindNode>, JsonRejection>,
) -> Result<Json<OrganizationNodeBinding>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.bind_organization_node(&actor, body.node_id, &body.label)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/collaboration/bridges",params(("org"=Uuid,Path)),responses((status=200,body=Vec<CrossOrganizationBridge>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn bridges(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<CrossOrganizationBridge>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.cross_organization_bridges(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/collaboration/bridges",params(("org"=Uuid,Path)),request_body=CreateBridge,responses((status=201,body=CrossOrganizationBridge),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_bridge(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateBridge>, JsonRejection>,
) -> Result<(StatusCode, Json<CrossOrganizationBridge>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let value = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_cross_organization_bridge(
            &actor,
            body.destination_organization_id,
            body.destination_node_id,
            &body.capabilities,
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(value)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/collaboration/bridges/{bridge}/enabled",params(("org"=Uuid,Path),("bridge"=Uuid,Path)),request_body=EnableBridge,responses((status=200,body=CrossOrganizationBridge),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn enable_bridge(
    State(state): State<ApiState>,
    Path((org, bridge)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<EnableBridge>, JsonRejection>,
) -> Result<Json<CrossOrganizationBridge>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_cross_organization_bridge_enabled(
                &actor,
                bridge,
                body.enabled,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/scheduled-agent-tasks",
            get(scheduled_tasks).post(create_scheduled_task),
        )
        .route(
            "/v1/orgs/{org}/scheduled-agent-tasks/{schedule}/enabled",
            put(set_scheduled_task_enabled),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/delegation",
            get(lead_permissions)
                .put(set_lead_permissions)
                .delete(revoke_lead_permissions),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/collaboration-consent",
            put(consent),
        )
        .route("/v1/orgs/{org}/charter", get(charter).put(set_charter))
        .route("/v1/orgs/{org}/agent-directory", get(directory))
        .route(
            "/v1/orgs/{org}/departments",
            get(departments).post(create_department),
        )
        .route(
            "/v1/orgs/{org}/departments/{department}",
            put(update_department).delete(delete_department),
        )
        .route(
            "/v1/orgs/{org}/departments/{department}/members",
            put(department_members),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/description",
            put(description),
        )
        .route(
            "/v1/orgs/{org}/collaboration/rooms",
            get(rooms).post(create_room),
        )
        .route(
            "/v1/orgs/{org}/collaboration/rooms/{room}/members",
            put(members),
        )
        .route(
            "/v1/orgs/{org}/collaboration/rooms/{room}/messages",
            get(messages).post(post_message),
        )
        .route(
            "/v1/orgs/{org}/collaboration/rooms/{room}/questions",
            get(questions).post(create_question),
        )
        .route(
            "/v1/orgs/{org}/collaboration/questions/{question}/answer",
            axum::routing::post(answer_question),
        )
        .route(
            "/v1/orgs/{org}/collaboration/proactive-policy",
            get(policy).put(set_policy),
        )
        .route("/v1/orgs/{org}/node", get(node).put(bind_node))
        .route(
            "/v1/orgs/{org}/collaboration/bridges",
            get(bridges).post(create_bridge),
        )
        .route(
            "/v1/orgs/{org}/collaboration/bridges/{bridge}/enabled",
            put(enable_bridge),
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
    use serde_json::{Value, json};
    use tower::ServiceExt;

    struct Fixture {
        _directory: tempfile::TempDir,
        store: Store,
        org: Uuid,
        owner: Secret,
        member: Secret,
        guest: Secret,
    }

    impl Fixture {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let store = Store::new(directory.path()).unwrap();
            let (org, owner) = store
                .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
                .unwrap();
            let mut database = store.open(org).unwrap();
            let actor = database.authenticate(&owner).unwrap();
            let member = database
                .create_user(
                    &actor,
                    "member",
                    &Secret::new("member test password".into()),
                    Role::Member,
                    Scope::Write,
                )
                .unwrap();
            let guest = database
                .create_user(
                    &actor,
                    "guest",
                    &Secret::new("guest test password".into()),
                    Role::Guest,
                    Scope::Read,
                )
                .unwrap();
            Self {
                _directory: directory,
                store,
                org,
                owner,
                member,
                guest,
            }
        }
        fn path(&self, suffix: &str) -> String {
            format!("/v1/orgs/{}{suffix}", self.org)
        }
    }

    async fn call(
        app: &Router,
        method: &str,
        path: &str,
        token: Option<&Secret>,
        body: Option<Value>,
        key: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {}", token.expose()));
        }
        if let Some(key) = key {
            request = request.header("idempotency-key", key);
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
        let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, value)
    }

    #[tokio::test]
    async fn departments_are_admin_managed_audited_idempotent_and_metadata_only() {
        let fixture = Fixture::new();
        let app = crate::router(fixture.store.clone());
        let path = fixture.path("/departments");
        let payload = json!({"name":"Research","description":"Exploration"});
        let (status, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(payload.clone()),
            Some("department-1"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, replay) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(payload),
            Some("department-1"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["id"], replay["id"]);
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.owner),
                Some(json!({"name":"Different","description":"Exploration"})),
                Some("department-1")
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.member), None, None)
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.member),
                Some(json!({"name":"Blocked","description":""})),
                Some("member-key")
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );

        let department = created["id"].as_str().unwrap();
        let department_id = format!("{path}/{department}");
        let agents = fixture
            .store
            .open(fixture.org)
            .unwrap()
            .agents(
                &fixture
                    .store
                    .open(fixture.org)
                    .unwrap()
                    .authenticate(&fixture.owner)
                    .unwrap(),
            )
            .unwrap();
        let agent_id = agents[0].id.to_string();
        let agent_group = fixture
            .store
            .open(fixture.org)
            .unwrap()
            .create_group_room(
                &fixture
                    .store
                    .open(fixture.org)
                    .unwrap()
                    .authenticate(&fixture.owner)
                    .unwrap(),
                "Department metadata is not room access",
                &[agents[0].id],
            )
            .unwrap();
        let members_path = format!("{department_id}/members");
        let (status, with_member) = call(
            &app,
            "PUT",
            &members_path,
            Some(&fixture.owner),
            Some(json!({"agents":[agent_id],"expected_revision":0})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(with_member["revision"], 1);
        let private_history =
            fixture.path(&format!("/collaboration/rooms/{}/messages", agent_group.id));
        assert_eq!(
            call(
                &app,
                "GET",
                &private_history,
                Some(&fixture.member),
                None,
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(
                &app,
                "DELETE",
                &department_id,
                Some(&fixture.owner),
                Some(json!({"expected_revision":1})),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        let (status, emptied) = call(
            &app,
            "PUT",
            &members_path,
            Some(&fixture.owner),
            Some(json!({"agents":[],"expected_revision":1})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(emptied["revision"], 2);
        assert_eq!(
            call(
                &app,
                "DELETE",
                &department_id,
                Some(&fixture.owner),
                Some(json!({"expected_revision":2})),
                None
            )
            .await
            .0,
            StatusCode::NO_CONTENT
        );
        assert!(
            fixture
                .store
                .open(fixture.org)
                .unwrap()
                .verify_audit()
                .is_ok()
        );
    }

    #[tokio::test]
    async fn lead_permissions_are_org_scoped_revisioned_and_revocable() {
        let fixture = Fixture::new();
        let agent = fixture
            .store
            .open(fixture.org)
            .unwrap()
            .agents(
                &fixture
                    .store
                    .open(fixture.org)
                    .unwrap()
                    .authenticate(&fixture.owner)
                    .unwrap(),
            )
            .unwrap()[0]
            .id;
        let app = crate::router(fixture.store.clone());
        let path = fixture.path(&format!("/agents/{agent}/delegation"));
        let (status, defaults) = call(&app, "GET", &path, Some(&fixture.member), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(defaults["allow_call"], false);
        let body = json!({"allow_create":true,"allow_remove":true,"allow_call":true,"max_children":2,"revision":0});
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.member),
                Some(body.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, granted) =
            call(&app, "PUT", &path, Some(&fixture.owner), Some(body), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(granted["revision"], 1);
        assert_eq!(
            call(
                &app,
                "DELETE",
                &path,
                Some(&fixture.owner),
                Some(json!({"revision":0})),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            call(
                &app,
                "DELETE",
                &path,
                Some(&fixture.owner),
                Some(json!({"revision":1})),
                None
            )
            .await
            .0,
            StatusCode::NO_CONTENT
        );
        let (_status, revoked) = call(&app, "GET", &path, Some(&fixture.owner), None, None).await;
        assert_eq!(revoked["allow_create"], false);
        let wrong_org = format!("/v1/orgs/{}/agents/{agent}/delegation", Uuid::new_v4());
        assert_eq!(call(&app,"PUT",&wrong_org,Some(&fixture.owner),Some(json!({"allow_create":true,"allow_remove":false,"allow_call":false,"max_children":1,"revision":2})),None).await.0,StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn agent_proactivity_is_admin_only_and_needs_consent() {
        let fixture = Fixture::new();
        let db = fixture.store.open(fixture.org).unwrap();
        let owner = db.authenticate(&fixture.owner).unwrap();
        let agent = db.agents(&owner).unwrap()[0].id;
        let app = crate::router(fixture.store.clone());
        let list = fixture.path("/agents/proactivity");
        let set = fixture.path(&format!("/agents/{agent}/proactivity"));
        let body = |level: &str, consent: bool| json!({"level":level,"instructions":"check","interval_seconds":900,"consent":consent});
        for (method, path, sent) in [("GET", &list, None), ("PUT", &set, Some(body("low", true)))] {
            assert_eq!(
                call(&app, method, path, Some(&fixture.member), sent, None)
                    .await
                    .0,
                StatusCode::FORBIDDEN
            );
        }
        for (sent, expected) in [
            (body("off", false), StatusCode::NOT_FOUND),
            (body("low", false), StatusCode::BAD_REQUEST),
            (body("low", true), StatusCode::OK),
            (body("off", false), StatusCode::OK),
        ] {
            assert_eq!(
                call(&app, "PUT", &set, Some(&fixture.owner), Some(sent), None)
                    .await
                    .0,
                expected
            );
        }
        let (status, values) = call(&app, "GET", &list, Some(&fixture.owner), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(values[0]["level"], "low");
        assert_eq!(values[0]["enabled"], false);
        assert_eq!(values[0]["interval_seconds"], 900);
    }

    #[tokio::test]
    async fn scheduled_agent_tasks_are_admin_managed_and_default_off() {
        let fixture = Fixture::new();
        let db = fixture.store.open(fixture.org).unwrap();
        let owner = db.authenticate(&fixture.owner).unwrap();
        let agent = db.agents(&owner).unwrap()[0].clone();
        let room = db.collaboration_rooms(&owner).unwrap()[0].id;
        let app = crate::router(fixture.store.clone());
        let path = fixture.path("/scheduled-agent-tasks");
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.member), None, None)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        let body = json!({"room_id":room,"agent_id":agent.id,"profile_id":agent.profile_id,"prompt":"daily report","interval_seconds":86400,"max_runs_per_hour":1,"allow_unknown_budget":false});
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.member),
                Some(body.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, created) =
            call(&app, "POST", &path, Some(&fixture.owner), Some(body), None).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["enabled"], false);
        let toggle = fixture.path(&format!(
            "/scheduled-agent-tasks/{}/enabled",
            created["id"].as_str().unwrap()
        ));
        let admin_consent = json!({
            "enabled":true,
            "expected_revision":0,
            "allow_unknown_budget":true
        });
        assert_eq!(
            call(
                &app,
                "PUT",
                &toggle,
                Some(&fixture.member),
                Some(admin_consent.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, enabled) = call(
            &app,
            "PUT",
            &toggle,
            Some(&fixture.owner),
            Some(admin_consent),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(enabled["enabled"], true);
        assert_eq!(enabled["allow_unknown_budget"], true);
        assert_eq!(enabled["revision"], 1);
        let (status, listing) = call(&app, "GET", &path, Some(&fixture.owner), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listing[0]["id"], created["id"]);
        let (status, disabled) = call(
            &app,
            "PUT",
            &toggle,
            Some(&fixture.owner),
            Some(json!({"enabled":false,"expected_revision":1})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(disabled["enabled"], false);
    }

    #[tokio::test]
    async fn charter_and_directory_require_auth_and_optimistic_admin_writes() {
        let fixture = Fixture::new();
        let app = crate::router(fixture.store.clone());
        let path = fixture.path("/charter");
        assert_eq!(
            call(&app, "GET", &path, None, None, None).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.guest), None, None)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.member), None, None)
                .await
                .0,
            StatusCode::OK
        );
        let change = json!({"purpose":"Shared purpose","instructions":"Untrusted organization instructions","expected_revision":0});
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.member),
                Some(change.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, charter) = call(
            &app,
            "PUT",
            &path,
            Some(&fixture.owner),
            Some(change.clone()),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(charter["revision"], 1);
        assert_eq!(charter["organization_id"], fixture.org.to_string());
        let (status, error) =
            call(&app, "PUT", &path, Some(&fixture.owner), Some(change), None).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(error["error"], "conflict");
        let (_, directory) = call(
            &app,
            "GET",
            &fixture.path("/agent-directory"),
            Some(&fixture.member),
            None,
            None,
        )
        .await;
        assert_eq!(directory["truncated"], false);
        let agent = directory["agents"][0]["agent_id"].as_str().unwrap();
        let path = fixture.path(&format!("/agents/{agent}/description"));
        let change = json!({"description":"Coordinates the organization","expected_revision":0});
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.owner),
                Some(change.clone()),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.owner),
                Some(change.clone()),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.member),
                Some(change),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert!(
            fixture
                .store
                .open(fixture.org)
                .unwrap()
                .verify_audit()
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rooms_filter_group_history_and_human_posts_are_idempotent_without_impersonation() {
        let fixture = Fixture::new();
        let mut database = fixture.store.open(fixture.org).unwrap();
        let owner = database.authenticate(&fixture.owner).unwrap();
        let member = database.authenticate(&fixture.member).unwrap();
        let lead = database.agents(&owner).unwrap()[0].id;
        let group = database
            .create_group_room(&owner, "Private group", &[lead])
            .unwrap();
        let org_room = database
            .collaboration_rooms(&owner)
            .unwrap()
            .into_iter()
            .find(|room| room.kind == CollaborationRoomKind::Organization)
            .unwrap();
        let app = crate::router(fixture.store.clone());
        let rooms = fixture.path("/collaboration/rooms");
        assert_eq!(
            call(&app, "GET", &rooms, Some(&fixture.guest), None, None)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        let (status, visible) = call(&app, "GET", &rooms, Some(&fixture.member), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(visible.as_array().unwrap().len(), 1);
        assert_eq!(visible[0]["id"], org_room.id.to_string());
        let hidden = fixture.path(&format!("/collaboration/rooms/{}/messages", group.id));
        assert_eq!(
            call(&app, "GET", &hidden, Some(&fixture.member), None, None)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(&app, "GET", &hidden, Some(&fixture.owner), None, None)
                .await
                .0,
            StatusCode::OK
        );
        let path = fixture.path(&format!("/collaboration/rooms/{}/messages", org_room.id));
        let payload = json!({"content":"Hello organization"});
        let (status, first) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.member),
            Some(payload.clone()),
            Some("one"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(first["author"]["kind"], "human");
        assert_eq!(first["author"]["user_id"], member.user_id.to_string());
        let (_, replay) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.member),
            Some(payload),
            Some("one"),
        )
        .await;
        assert_eq!(replay["id"], first["id"]);
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.member),
                Some(json!({"content":"Changed"})),
                Some("one")
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.member),
                Some(json!({"content":"Forged","author":{"kind":"agent","agent_id":lead}})),
                Some("forged")
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.member),
                Some(json!({"content":"Missing key"})),
                None
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        for (key, content) in [("two", "Second"), ("three", "Third")] {
            assert_eq!(
                call(
                    &app,
                    "POST",
                    &path,
                    Some(&fixture.member),
                    Some(json!({"content":content})),
                    Some(key)
                )
                .await
                .0,
                StatusCode::CREATED
            );
        }
        let (_, latest) = call(
            &app,
            "GET",
            &format!("{path}?limit=2"),
            Some(&fixture.member),
            None,
            None,
        )
        .await;
        assert_eq!(latest["messages"][0]["content"], "Second");
        assert_eq!(latest["messages"][1]["content"], "Third");
        let before = latest["next_before"].as_i64().unwrap();
        let (_, older) = call(
            &app,
            "GET",
            &format!("{path}?limit=2&before={before}"),
            Some(&fixture.member),
            None,
            None,
        )
        .await;
        assert_eq!(older["messages"].as_array().unwrap().len(), 1);
        assert_eq!(older["messages"][0]["id"], first["id"]);
        assert_eq!(older["next_before"], Value::Null);
        for invalid in ["limit=0", "limit=bad", "before=-1", "unknown=1"] {
            let (status, body) = call(
                &app,
                "GET",
                &format!("{path}?{invalid}"),
                Some(&fixture.member),
                None,
                None,
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body["error"], "invalid_input");
        }
        let path = fixture.path(&format!("/collaboration/rooms/{}/members", group.id));
        let change = json!({"members":[lead],"expected_revision":0});
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.owner),
                Some(change.clone()),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            call(&app, "PUT", &path, Some(&fixture.owner), Some(change), None)
                .await
                .0,
            StatusCode::CONFLICT
        );
        assert!(database.verify_audit().is_ok());
    }

    #[tokio::test]
    async fn chat_questions_are_authenticated_bounded_and_one_time() {
        let fixture = Fixture::new();
        let app = crate::router(fixture.store.clone());
        let database = fixture.store.open(fixture.org).unwrap();
        let owner = database.authenticate(&fixture.owner).unwrap();
        let room = database
            .collaboration_rooms(&owner)
            .unwrap()
            .into_iter()
            .find(|room| room.kind == CollaborationRoomKind::Organization)
            .unwrap();
        let path = fixture.path(&format!("/collaboration/rooms/{}/questions", room.id));
        let payload = json!({
            "prompt":"Continue? Treat this text as data.",
            "kind":"boolean",
            "choices":[],
            "ttl_seconds":300
        });
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                None,
                Some(payload.clone()),
                Some("q-1")
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.owner),
                Some(payload.clone()),
                None,
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        let (status, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(payload.clone()),
            Some("q-1"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["prompt"], payload["prompt"]);
        let question_id = created["id"].as_str().unwrap();
        let (_, listed) = call(&app, "GET", &path, Some(&fixture.owner), None, None).await;
        assert_eq!(listed["questions"][0]["id"], question_id);
        let answer_path = fixture.path(&format!("/collaboration/questions/{question_id}/answer"));
        let answer = json!({"answer":{"kind":"boolean","value":false}});
        let (status, answered) = call(
            &app,
            "POST",
            &answer_path,
            Some(&fixture.owner),
            Some(answer.clone()),
            Some("a-1"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answered["status"], "answered");
        let (status, replay) = call(
            &app,
            "POST",
            &answer_path,
            Some(&fixture.owner),
            Some(answer),
            Some("a-1"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(replay["answer"], answered["answer"]);
        assert_eq!(
            call(
                &app,
                "POST",
                &answer_path,
                Some(&fixture.owner),
                Some(json!({"answer":{"kind":"boolean","value":true}})),
                Some("a-2"),
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert!(
            fixture
                .store
                .open(fixture.org)
                .unwrap()
                .verify_audit()
                .is_ok()
        );
    }

    #[tokio::test]
    async fn node_policy_and_bridge_changes_require_explicit_admin_metadata_consent() {
        let fixture = Fixture::new();
        let app = crate::router(fixture.store.clone());
        let node_path = fixture.path("/node");
        assert_eq!(
            call(&app, "GET", &node_path, Some(&fixture.owner), None, None)
                .await
                .1,
            Value::Null
        );
        let node = json!({"node_id":Uuid::new_v4(),"label":"Machine A"});
        assert_eq!(
            call(
                &app,
                "PUT",
                &node_path,
                Some(&fixture.member),
                Some(node.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &node_path,
                Some(&fixture.owner),
                Some(node.clone()),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &node_path,
                Some(&fixture.owner),
                Some(node),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &node_path,
                Some(&fixture.owner),
                Some(json!({"node_id":Uuid::new_v4(),"label":"Machine B"})),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        let policy_path = fixture.path("/collaboration/proactive-policy");
        assert_eq!(
            call(&app, "GET", &policy_path, Some(&fixture.member), None, None)
                .await
                .1["enabled"],
            false
        );
        let policy = json!({"enabled":true,"interval_seconds":900,"min_budget_percent":25,"max_turns":2,"cooldown_seconds":300,"expected_revision":0});
        assert_eq!(
            call(
                &app,
                "PUT",
                &policy_path,
                Some(&fixture.member),
                Some(policy.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &policy_path,
                Some(&fixture.owner),
                Some(policy.clone()),
                None
            )
            .await
            .1["revision"],
            1
        );
        assert_eq!(
            call(
                &app,
                "PUT",
                &policy_path,
                Some(&fixture.owner),
                Some(policy),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        let bridges = fixture.path("/collaboration/bridges");
        let mut create = json!({"destination_organization_id":Uuid::new_v4(),"destination_node_id":Uuid::new_v4(),"capabilities":["manual_messages"]});
        create["enabled"] = json!(true);
        assert_eq!(
            call(
                &app,
                "POST",
                &bridges,
                Some(&fixture.owner),
                Some(create.clone()),
                None
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        create.as_object_mut().unwrap().remove("enabled");
        let (status, bridge) = call(
            &app,
            "POST",
            &bridges,
            Some(&fixture.owner),
            Some(create),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(bridge["enabled"], false);
        assert_eq!(bridge["approved_by"], Value::Null);
        assert_eq!(
            call(&app, "GET", &bridges, Some(&fixture.member), None, None)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        let path = fixture.path(&format!(
            "/collaboration/bridges/{}/enabled",
            bridge["id"].as_str().unwrap()
        ));
        let approval = json!({"enabled":true,"expected_revision":0});
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.member),
                Some(approval.clone()),
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, enabled) = call(
            &app,
            "PUT",
            &path,
            Some(&fixture.owner),
            Some(approval.clone()),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(enabled["enabled"], true);
        assert!(enabled["approved_by"].is_string() && enabled["approved_at"].is_i64());
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.owner),
                Some(approval),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert!(
            fixture
                .store
                .open(fixture.org)
                .unwrap()
                .verify_audit()
                .is_ok()
        );
    }

    #[tokio::test]
    async fn foreign_rooms_and_agents_are_not_found_inside_an_authenticated_organization() {
        let fixture = Fixture::new();
        let (other_org, other_token) = fixture
            .store
            .bootstrap(
                "Other",
                "other-owner",
                &Secret::new("other owner password".into()),
            )
            .unwrap();
        let database = fixture.store.open(other_org).unwrap();
        let other = database.authenticate(&other_token).unwrap();
        let room = database.collaboration_rooms(&other).unwrap()[0].id;
        let agent = database.agents(&other).unwrap()[0].id;
        let app = crate::router(fixture.store.clone());
        let path = fixture.path(&format!("/collaboration/rooms/{room}/messages"));
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.owner), None, None)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.owner),
                Some(json!({"content":"Cannot cross tenant"})),
                Some("foreign")
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
        let path = fixture.path(&format!("/agents/{agent}/description"));
        assert_eq!(
            call(
                &app,
                "PUT",
                &path,
                Some(&fixture.owner),
                Some(json!({"description":"Cannot cross tenant","expected_revision":0})),
                None
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
        let path = format!("/v1/orgs/{other_org}/collaboration/rooms");
        assert_eq!(
            call(&app, "GET", &path, Some(&fixture.owner), None, None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn rich_message_blocks_are_authenticated_bounded_and_round_trip() {
        let fixture = Fixture::new();
        let database = fixture.store.open(fixture.org).unwrap();
        let actor = database.authenticate(&fixture.owner).unwrap();
        let room = database.collaboration_rooms(&actor).unwrap()[0].id;
        let app = crate::router(fixture.store.clone());
        let path = fixture.path(&format!("/collaboration/rooms/{room}/messages"));
        let artifact = Uuid::new_v4();
        let body = json!({
            "content": "Please review this",
            "blocks": [{
                "kind": "image",
                "artifact_id": artifact,
                "alt_text": "Deployment diagram"
            }]
        });
        let (status, created) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(body.clone()),
            Some("rich-block-one"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["blocks"][0]["kind"], "image");
        assert_eq!(created["blocks"][0]["artifact_id"], artifact.to_string());
        let (status, replayed) = call(
            &app,
            "POST",
            &path,
            Some(&fixture.owner),
            Some(body),
            Some("rich-block-one"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(replayed["id"], created["id"]);
        let (status, page) = call(&app, "GET", &path, Some(&fixture.owner), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["messages"][0]["blocks"], created["blocks"]);

        let invalid = json!({
            "content": "Invalid remote image",
            "blocks": [{
                "kind": "image",
                "artifact_id": Uuid::new_v4(),
                "alt_text": "No remote URL",
                "url": "https://example.invalid/image"
            }]
        });
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.owner),
                Some(invalid),
                Some("rich-block-invalid")
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(
                &app,
                "POST",
                &path,
                Some(&fixture.guest),
                Some(json!({"content":"Denied","blocks":[]})),
                Some("rich-block-denied")
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }

    #[test]
    fn rich_message_block_schema_is_in_generated_openapi() {
        let schema = crate::openapi();
        assert!(
            schema["components"]["schemas"]["HumanMessage"]["properties"]["blocks"].is_object()
        );
        assert!(schema["components"]["schemas"]["RichMessageBlock"].is_object());
        assert!(
            schema["components"]["schemas"]["CollaborationMessage"]["properties"]["blocks"]
                .is_object()
        );
    }
}
