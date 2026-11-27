//! Admin-managed, versioned agent skills and immutable task-scoped snapshots.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use botbook_core::{AgentSkill, Error, TaskSkillSnapshot, Uuid};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetSkill {
    name: String,
    description: String,
    body: String,
    expected_revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteQuery {
    expected_revision: i64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/skills",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=[AgentSkill]),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn list_agent_skills(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Vec<AgentSkill>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.agent_skills(&actor, agent)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/skills/{key}",params(("org"=Uuid,Path),("agent"=Uuid,Path),("key"=String,Path)),request_body=SetSkill,responses((status=200,body=AgentSkill),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
async fn set_agent_skill(
    State(state): State<ApiState>,
    Path((org, agent, key)): Path<(Uuid, Uuid, String)>,
    headers: HeaderMap,
    body: Result<Json<SetSkill>, JsonRejection>,
) -> Result<Json<AgentSkill>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_agent_skill(
                &actor,
                agent,
                botbook_store::AgentSkillInput::new(
                    &key,
                    &body.name,
                    &body.description,
                    &body.body,
                    body.expected_revision,
                ),
            )
        })
        .await?,
    ))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/agents/{agent}/skills/{key}",params(("org"=Uuid,Path),("agent"=Uuid,Path),("key"=String,Path),("expected_revision"=i64,Query)),responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
async fn delete_agent_skill(
    State(state): State<ApiState>,
    Path((org, agent, key)): Path<(Uuid, Uuid, String)>,
    headers: HeaderMap,
    query: Result<Query<DeleteQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<StatusCode, ApiError> {
    let Query(query) = query.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.delete_agent_skill(&actor, agent, &key, query.expected_revision)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/tasks/{task}/skills",params(("org"=Uuid,Path),("task"=Uuid,Path)),responses((status=200,body=[TaskSkillSnapshot]),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn task_skill_snapshots(
    State(state): State<ApiState>,
    Path((org, task)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Vec<TaskSkillSnapshot>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.task_skill_snapshots(&actor, task)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/agents/{agent}/skills",
            get(list_agent_skills),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/skills/{key}",
            axum::routing::put(set_agent_skill).delete(delete_agent_skill),
        )
        .route(
            "/v1/orgs/{org}/tasks/{task}/skills",
            get(task_skill_snapshots),
        )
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

    #[tokio::test]
    async fn agent_skills_require_admin_and_task_snapshots_are_immutable() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap(
                "Skills API",
                "owner",
                &Secret::new("skills api owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let profile = db
            .create_profile(&owner, "skills-profile", DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&owner, "skills-agent", profile.id).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "skills-member",
                &Secret::new("skills api member password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        drop(db);

        let app = crate::router(store.clone());
        let agent_path = format!("/v1/orgs/{org}/agents/{}/skills/summary", agent.id);
        let response = app.clone().oneshot(
            Request::builder()
                .method("PUT")
                .uri(&agent_path)
                .header("authorization", format!("Bearer {}", owner_token.expose()))
                .header("content-type", "application/json")
                .body(Body::from(json!({"name":"Summary","description":"","body":"Keep answers concise.","expected_revision":0}).to_string()))
                .unwrap(),
        ).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let created: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap();
        assert_eq!(created["revision"], 1);
        assert_eq!(created["trust_boundary"], "untrusted_context");

        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let task = db
            .enqueue_request(
                &owner,
                &botbook_core::EnqueueRequest {
                    input: "private task",
                    shared: false,
                    approval: false,
                    key: "skills-task",
                    execution: &botbook_core::Execution::Mock,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        drop(db);

        let stale = app.clone().oneshot(
            Request::builder()
                .method("PUT")
                .uri(&agent_path)
                .header("authorization", format!("Bearer {}", owner_token.expose()))
                .header("content-type", "application/json")
                .body(Body::from(json!({"name":"Summary","description":"","body":"replayed body","expected_revision":0}).to_string()))
                .unwrap(),
        ).await.unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);

        let malformed = app.clone().oneshot(
            Request::builder()
                .method("PUT")
                .uri(&agent_path)
                .header("authorization", format!("Bearer {}", owner_token.expose()))
                .header("content-type", "application/json")
                .body(Body::from(json!({"name":"Summary","description":"","body":"new","expected_revision":1,"execute":"echo bad"}).to_string()))
                .unwrap(),
        ).await.unwrap();
        assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);

        let oversize = app.clone().oneshot(
            Request::builder()
                .method("PUT")
                .uri(&agent_path)
                .header("authorization", format!("Bearer {}", owner_token.expose()))
                .header("content-type", "application/json")
                .body(Body::from(json!({"name":"Summary","description":"","body":"x".repeat(botbook_core::skills::MAX_SKILL_BODY_BYTES + 1),"expected_revision":1}).to_string()))
                .unwrap(),
        ).await.unwrap();
        assert_eq!(oversize.status(), StatusCode::BAD_REQUEST);

        let task_path = format!("/v1/orgs/{org}/tasks/{}/skills", task.id);
        let member = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/orgs/{org}/agents/{}/skills", agent.id))
                    .header("authorization", format!("Bearer {}", member_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member.status(), StatusCode::FORBIDDEN);

        let snapshot = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&task_path)
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(snapshot.status(), StatusCode::OK);
        let snapshot: Value =
            serde_json::from_slice(&to_bytes(snapshot.into_body(), 32768).await.unwrap()).unwrap();
        assert_eq!(snapshot[0]["body"], "Keep answers concise.");
        assert_eq!(snapshot[0]["revision"], 1);

        let update = app.clone().oneshot(
            Request::builder()
                .method("PUT")
                .uri(&agent_path)
                .header("authorization", format!("Bearer {}", owner_token.expose()))
                .header("content-type", "application/json")
                .body(Body::from(json!({"name":"Summary","description":"","body":"A newer version.","expected_revision":1}).to_string()))
                .unwrap(),
        ).await.unwrap();
        assert_eq!(update.status(), StatusCode::OK);
        let unchanged = app
            .oneshot(
                Request::builder()
                    .uri(&task_path)
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unchanged.status(), StatusCode::OK);
        let unchanged: Value =
            serde_json::from_slice(&to_bytes(unchanged.into_body(), 32768).await.unwrap()).unwrap();
        assert_eq!(unchanged[0]["body"], "Keep answers concise.");
        let (other_org, other_token) = store
            .bootstrap(
                "Other skills organization",
                "other-owner",
                &Secret::new("other skills owner password".into()),
            )
            .unwrap();
        let foreign = app_for_store(store, &other_token, other_org, agent.id).await;
        assert_eq!(foreign, StatusCode::NOT_FOUND);
        assert!(crate::openapi()["paths"]["/v1/orgs/{org}/tasks/{task}/skills"]["get"].is_object());
    }

    async fn app_for_store(
        store: Store,
        token: &Secret,
        org: botbook_core::Uuid,
        agent: botbook_core::Uuid,
    ) -> StatusCode {
        let app = crate::router(store);
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/orgs/{org}/agents/{agent}/skills"))
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        response.status()
    }
}
