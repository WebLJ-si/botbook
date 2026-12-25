//! Organization-local remote-desktop approval metadata. No screen transport exists here.
use super::{ApiError, ApiState, bearer, db, desktop_gateway};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use botbook_core::{Error, Uuid, remote_desktop::*};
use botbook_drivers::desktop_containers::{DESKTOP_USER, DesktopContainerInfo};
use botbook_store::{
    MAX_REMOTE_DESKTOP_CONTROL_TTL_SECONDS, MAX_REMOTE_DESKTOP_SESSION_TTL_SECONDS, Store,
};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ApproveNode {
    label: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RequestSession {
    task_id: Uuid,
    lifetime_seconds: u32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GrantControl {
    lifetime_seconds: u32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RevokeControl {
    expected_revision: i64,
}

#[utoipa::path(get,path="/v1/orgs/{org}/remote-desktop/nodes",params(("org"=Uuid,Path)),responses((status=200,body=Vec<RemoteDesktopNode>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn nodes(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<RemoteDesktopNode>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.remote_desktop_nodes(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/nodes",params(("org"=Uuid,Path)),request_body=ApproveNode,responses((status=201,body=RemoteDesktopNode),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn approve_node(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<ApproveNode>, JsonRejection>,
) -> Result<(StatusCode, Json<RemoteDesktopNode>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let node = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.approve_remote_desktop_node(&actor, &body.label)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(node)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/nodes/{node}/revoke",params(("org"=Uuid,Path),("node"=Uuid,Path)),responses((status=200,body=RemoteDesktopNode),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn revoke_node(
    State(state): State<ApiState>,
    Path((org, node)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<RemoteDesktopNode>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.revoke_remote_desktop_node(&actor, node)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/nodes/{node}/sessions",params(("org"=Uuid,Path),("node"=Uuid,Path)),request_body=RequestSession,responses((status=201,body=RemoteDesktopSession),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn request_session(
    State(state): State<ApiState>,
    Path((org, node)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RequestSession>, JsonRejection>,
) -> Result<(StatusCode, Json<RemoteDesktopSession>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    if !(60..=MAX_REMOTE_DESKTOP_SESSION_TTL_SECONDS).contains(&body.lifetime_seconds) {
        return Err(Error::InvalidInput.into());
    }
    let session = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.request_remote_desktop_session(&actor, node, body.task_id, body.lifetime_seconds)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(session)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/sessions/{session}/approve",params(("org"=Uuid,Path),("session"=Uuid,Path)),responses((status=200,body=RemoteDesktopSession),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn approve_session(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<RemoteDesktopSession>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.approve_remote_desktop_session(&actor, session)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/sessions/{session}/revoke",params(("org"=Uuid,Path),("session"=Uuid,Path)),responses((status=200,body=RemoteDesktopSession),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn revoke_session(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<RemoteDesktopSession>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.revoke_remote_desktop_session(&actor, session)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/sessions/{session}/control-grants",params(("org"=Uuid,Path),("session"=Uuid,Path)),request_body=GrantControl,responses((status=201,body=RemoteDesktopControlGrant),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn grant_control(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<GrantControl>, JsonRejection>,
) -> Result<(StatusCode, Json<RemoteDesktopControlGrant>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    if !(1..=MAX_REMOTE_DESKTOP_CONTROL_TTL_SECONDS).contains(&body.lifetime_seconds) {
        return Err(Error::InvalidInput.into());
    }
    let grant = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.grant_remote_desktop_control(&actor, session, body.lifetime_seconds)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(grant)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/remote-desktop/sessions/{session}/control-grants/{grant}/revoke",params(("org"=Uuid,Path),("session"=Uuid,Path),("grant"=Uuid,Path)),request_body=RevokeControl,responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn revoke_control(
    State(state): State<ApiState>,
    Path((org, session, grant)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RevokeControl>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.revoke_remote_desktop_control(&actor, session, grant, body.expected_revision)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/remote-desktop/sessions/{session}",params(("org"=Uuid,Path),("session"=Uuid,Path)),responses((status=200,body=RemoteDesktopSession),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn get_session(
    State(state): State<ApiState>,
    Path((org, session)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<RemoteDesktopSession>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.remote_desktop_session(&actor, session)
        })
        .await?,
    ))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetSandboxNode {
    node_id: Option<Uuid>,
}

#[derive(serde::Serialize, ToSchema)]
pub(super) struct SandboxBindingsView {
    agents: std::collections::BTreeMap<Uuid, Uuid>,
    departments: std::collections::BTreeMap<Uuid, Uuid>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/sandbox-bindings",params(("org"=Uuid,Path)),responses((status=200,body=SandboxBindingsView),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn sandbox_bindings(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<SandboxBindingsView>, ApiError> {
    let bindings = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.list_sandbox_bindings(&actor)
    })
    .await?;
    Ok(Json(SandboxBindingsView {
        agents: bindings.agents,
        departments: bindings.departments,
    }))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/sandbox-node",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetSandboxNode,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set_agent_sandbox_node(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetSandboxNode>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_agent_sandbox_node(&actor, agent, body.node_id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put,path="/v1/orgs/{org}/departments/{department}/sandbox-node",params(("org"=Uuid,Path),("department"=Uuid,Path)),request_body=SetSandboxNode,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set_department_sandbox_node(
    State(state): State<ApiState>,
    Path((org, department)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetSandboxNode>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_department_sandbox_node(&actor, department, body.node_id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateDesktopContainer {
    label: String,
    #[serde(default = "default_cpus")]
    cpus: u8,
    #[serde(default = "default_mem")]
    memory_mb: u32,
    #[serde(default = "default_port")]
    port: u16,
}
fn default_cpus() -> u8 {
    2
}
fn default_mem() -> u32 {
    2048
}
fn default_port() -> u16 {
    3001
}

#[derive(serde::Serialize, ToSchema)]
pub(super) struct DesktopContainerView {
    name: String,
    state: String,
    status: String,
    cpu_percent: String,
    mem_usage: String,
    mem_percent: String,
    net_io: String,
    url: Option<String>,
    web_path: Option<String>,
    logs: String,
    has_password: bool,
    /// The desktop's own sign-in, sent to administrators only.
    username: Option<String>,
    password: Option<String>,
}

#[derive(serde::Serialize, ToSchema)]
pub(super) struct DesktopContainersView {
    enabled: bool,
    docker_reachable: bool,
    /// Whether the caller may open and control desktops.
    manage: bool,
    /// Whether an existing desktop can be restarted to receive a web path and a sign-in.
    can_restart: bool,
    containers: Vec<DesktopContainerView>,
}

/// Only an administrator may open a desktop, so only they get its address, logs and sign-in.
fn container_view(
    store: &Store,
    c: DesktopContainerInfo,
    manage: bool,
) -> botbook_core::Result<DesktopContainerView> {
    let password = (manage && c.has_password)
        .then(|| store.desktop_password(&c.name))
        .transpose()?;
    Ok(DesktopContainerView {
        name: c.name,
        state: c.state,
        status: c.status,
        cpu_percent: c.cpu_percent,
        mem_usage: c.mem_usage,
        mem_percent: c.mem_percent,
        net_io: c.net_io,
        url: c.url.filter(|_| manage),
        web_path: c.web_path.filter(|_| manage),
        logs: if manage { c.logs } else { String::new() },
        has_password: c.has_password,
        username: password.as_ref().map(|_| DESKTOP_USER.to_owned()),
        password: password.map(|value| value.expose().to_owned()),
    })
}

#[utoipa::path(get,path="/v1/orgs/{org}/desktop-containers",params(("org"=Uuid,Path)),responses((status=200,body=DesktopContainersView),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn desktop_containers(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let store = state.store.clone();
    let manage = db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)?;
        Ok(actor.admin().is_ok())
    })
    .await?;
    let res = tokio::task::spawn_blocking(move || botbook_drivers::desktop_containers::list(org))
        .await
        .map_err(|_| Error::DriverUnavailable)?;
    let view = DesktopContainersView {
        enabled: res.enabled,
        docker_reachable: res.docker_reachable,
        manage,
        can_restart: botbook_drivers::desktop_containers::proxy_available(),
        containers: res
            .containers
            .into_iter()
            .map(|c| container_view(&store, c, manage))
            .collect::<botbook_core::Result<_>>()?,
    };
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(view)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/desktop-containers",params(("org"=Uuid,Path)),request_body=CreateDesktopContainer,responses((status=201,body=RemoteDesktopNode),(status=400),(status=401),(status=403),(status=503)),security(("bearer"=[])))]
pub(super) async fn create_desktop_container(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateDesktopContainer>, JsonRejection>,
) -> Result<(StatusCode, Json<RemoteDesktopNode>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let label = body.label.trim().to_owned();
    let label_for_docker = label.clone();
    let cpus = body.cpus;
    let mem = body.memory_mb;
    let port = body.port;
    let token = bearer(&headers)?;
    let store = state.store.clone();
    let audit_label = label.clone();
    db(state.store.clone(), org, token.clone(), move |db, actor| {
        db.record_desktop_container_action(&actor, &audit_label, "create")
    })
    .await?;
    let name = tokio::task::spawn_blocking(move || {
        botbook_drivers::desktop_containers::create(
            org,
            &label_for_docker,
            cpus,
            mem,
            port,
            |name| store.desktop_password(name),
        )
    })
    .await
    .map_err(|_| Error::DriverUnavailable)??;
    let password = state.store.desktop_password(&name)?;
    let node = db(state.store, org, token, move |db, actor| {
        db.approve_remote_desktop_node(&actor, &label)
    })
    .await;
    if node.is_err() {
        // A desktop without a node was reported as failed; do not leave it running.
        // shortcut: a failed removal is not reported, the desktop stays listed for manual removal.
        let _ = tokio::task::spawn_blocking(move || {
            botbook_drivers::desktop_containers::control(org, &name, "remove", &password)
        })
        .await;
    }
    Ok((StatusCode::CREATED, Json(node?)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/desktop-containers/{name}/{action}",params(("org"=Uuid,Path),("name"=String,Path),("action"=String,Path)),responses((status=204),(status=400),(status=401),(status=403),(status=503)),security(("bearer"=[])))]
pub(super) async fn control_desktop_container(
    State(state): State<ApiState>,
    Path((org, name, action)): Path<(Uuid, String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let audit_name = name.clone();
    let audit_action = action.clone();
    let password = state.store.desktop_password(&name)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        actor.admin()?;
        // Only lifecycle actions reach this route; create and open have their own routes.
        if !matches!(
            audit_action.as_str(),
            "start" | "stop" | "remove" | "expose"
        ) {
            return Err(Error::InvalidInput);
        }
        if !botbook_drivers::desktop_containers::owns_container_name(org, &audit_name) {
            return Err(Error::Forbidden);
        }
        db.record_desktop_container_action(&actor, &audit_name, &audit_action)
    })
    .await?;
    if action == "remove" {
        desktop_gateway::forget(&name);
    }
    tokio::task::spawn_blocking(move || {
        botbook_drivers::desktop_containers::control(org, &name, &action, &password)
    })
    .await
    .map_err(|_| Error::DriverUnavailable)??;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/desktop-containers",
            get(desktop_containers).post(create_desktop_container),
        )
        .route(
            "/v1/orgs/{org}/desktop-containers/{name}/{action}",
            post(control_desktop_container),
        )
        .route("/v1/orgs/{org}/sandbox-bindings", get(sandbox_bindings))
        .route(
            "/v1/orgs/{org}/agents/{agent}/sandbox-node",
            axum::routing::put(set_agent_sandbox_node),
        )
        .route(
            "/v1/orgs/{org}/departments/{department}/sandbox-node",
            axum::routing::put(set_department_sandbox_node),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/nodes",
            get(nodes).post(approve_node),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/nodes/{node}/revoke",
            post(revoke_node),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/nodes/{node}/sessions",
            post(request_session),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/sessions/{session}",
            get(get_session),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/sessions/{session}/approve",
            post(approve_session),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/sessions/{session}/revoke",
            post(revoke_session),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/sessions/{session}/control-grants",
            post(grant_control),
        )
        .route(
            "/v1/orgs/{org}/remote-desktop/sessions/{session}/control-grants/{grant}/revoke",
            post(revoke_control),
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

    #[test]
    fn only_an_administrator_gets_a_desktops_address_logs_and_sign_in() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let desktop = |has_password| DesktopContainerInfo {
            name: "botbook-desktop-a".into(),
            state: "running".into(),
            status: "ready".into(),
            cpu_percent: String::new(),
            mem_usage: String::new(),
            mem_percent: String::new(),
            net_io: String::new(),
            url: Some("https://0.0.0.0:31000".into()),
            web_path: Some("/desktop/botbook-desktop-a/".into()),
            logs: "pod log".into(),
            has_password,
        };
        let view = |has_password, manage| {
            serde_json::to_value(container_view(&store, desktop(has_password), manage).unwrap())
                .unwrap()
        };
        let reader = view(true, false);
        for hidden in ["url", "web_path", "username", "password"] {
            assert!(reader[hidden].is_null(), "{hidden}");
        }
        assert_eq!(reader["logs"], "");
        let admin = view(true, true);
        assert_eq!(admin["logs"], "pod log");
        assert_eq!(admin["username"], DESKTOP_USER);
        assert_eq!(
            admin["password"],
            store
                .desktop_password("botbook-desktop-a")
                .unwrap()
                .expose()
        );
        assert!(view(false, true)["password"].is_null());
    }

    fn request(
        method: &str,
        path: &str,
        token: Option<&Secret>,
        body: Option<Value>,
    ) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {}", token.expose()));
        }
        if body.is_some() {
            builder = builder.header("content-type", "application/json");
        }
        builder
            .body(
                body.map(|value| Body::from(value.to_string()))
                    .unwrap_or_else(Body::empty),
            )
            .unwrap()
    }

    async fn body(response: axum::response::Response) -> Value {
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn desktop_control_route_refuses_create_before_auditing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("First", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let db = store.open(org).unwrap();
        let before = db.verify_audit().unwrap();
        let response = crate::router(store.clone())
            .oneshot(request(
                "POST",
                &format!("/v1/orgs/{org}/desktop-containers/botbook-desktop-legacy/create"),
                Some(&token),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(db.verify_audit().unwrap(), before);
    }

    #[tokio::test]
    async fn desktop_control_rejects_foreign_and_unowned_workloads_before_external_operation() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("First", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let (other, _) = store
            .bootstrap("Other", "owner", &Secret::new("other password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let before = db.verify_audit().unwrap();
        let app = crate::router(store.clone());
        for name in [
            format!("botbook-desktop-{}-0123456789ab", other.simple()),
            "botbook-desktop-legacy".to_owned(),
        ] {
            let response = app
                .clone()
                .oneshot(request(
                    "POST",
                    &format!("/v1/orgs/{org}/desktop-containers/{name}/remove"),
                    Some(&token),
                    None,
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        assert_eq!(db.verify_audit().unwrap(), before);
        let actor = db.authenticate(&token).unwrap();
        db.record_desktop_container_action(&actor, "fixture-desktop", "stop")
            .unwrap();
        assert_eq!(db.verify_audit().unwrap(), before + 1);
        db.revoke_token(&actor, actor.token_id).unwrap();
        assert!(matches!(
            db.record_desktop_container_action(&actor, "fixture-desktop", "stop"),
            Err(Error::Unauthorized)
        ));
    }

    #[tokio::test]
    async fn node_and_session_api_enforces_org_roles_default_deny_and_separate_control_grant() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap("Test", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "member",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let reader_token = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader password 123".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let member = db.authenticate(&member_token).unwrap();
        let task_id = db
            .enqueue(
                &member,
                "desktop task",
                false,
                false,
                "remote-desktop-api-task",
            )
            .unwrap()
            .id;
        let other_task_id = db
            .enqueue(
                &owner,
                "other user's task",
                false,
                false,
                "remote-desktop-api-other-task",
            )
            .unwrap()
            .id;
        let (other_org, other_token) = store
            .bootstrap(
                "Other",
                "other-owner",
                &Secret::new("other owner password".into()),
            )
            .unwrap();
        let mut other_db = store.open(other_org).unwrap();
        let other_owner = other_db.authenticate(&other_token).unwrap();
        let foreign_task_id = other_db
            .enqueue(
                &other_owner,
                "foreign organization task",
                false,
                false,
                "remote-desktop-api-foreign-task",
            )
            .unwrap()
            .id;
        let app = crate::router(store);
        let nodes_path = format!("/v1/orgs/{org}/remote-desktop/nodes");
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &nodes_path,
                    None,
                    Some(json!({"label":"host"}))
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &nodes_path,
                    Some(&member_token),
                    Some(json!({"label":"host"}))
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &nodes_path,
                    Some(&reader_token),
                    Some(json!({"label":"host"})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        for token in [&member_token, &reader_token] {
            assert_eq!(
                app.clone()
                    .oneshot(request("GET", &nodes_path, Some(token), None))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            app.clone()
                .oneshot(request("GET", &nodes_path, Some(&owner_token), None))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let empty_nodes: Value = body(
            app.clone()
                .oneshot(request("GET", &nodes_path, Some(&owner_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(empty_nodes.as_array().unwrap().len(), 0);
        let node_response = app
            .clone()
            .oneshot(request(
                "POST",
                &nodes_path,
                Some(&owner_token),
                Some(json!({"label":"desktop"})),
            ))
            .await
            .unwrap();
        assert_eq!(node_response.status(), StatusCode::CREATED);
        let node: Value = body(node_response).await;
        let node_id = node["id"].as_str().unwrap();
        assert_eq!(node["state"], "approved");
        for token in [&member_token, &reader_token] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        &format!("{nodes_path}/{node_id}/revoke"),
                        Some(token),
                        None,
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        let request_path = format!("{nodes_path}/{node_id}/sessions");
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &request_path,
                    Some(&reader_token),
                    Some(json!({"task_id":task_id,"lifetime_seconds":300})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &request_path,
                    Some(&member_token),
                    Some(json!({"task_id":other_task_id,"lifetime_seconds":300})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &request_path,
                    Some(&member_token),
                    Some(json!({"task_id":foreign_task_id,"lifetime_seconds":300})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        let pending_response = app
            .clone()
            .oneshot(request(
                "POST",
                &request_path,
                Some(&member_token),
                Some(json!({"task_id":task_id,"lifetime_seconds":300})),
            ))
            .await
            .unwrap();
        assert_eq!(pending_response.status(), StatusCode::CREATED);
        let pending: Value = body(pending_response).await;
        let session_id = pending["id"].as_str().unwrap();
        assert_eq!(pending["state"], "pending");
        assert_eq!(pending["task_id"], task_id.to_string());
        assert_eq!(pending["view_allowed"], false);
        assert_eq!(pending["input_allowed"], false);
        let session_path = format!("/v1/orgs/{org}/remote-desktop/sessions/{session_id}");
        assert_eq!(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&reader_token), None))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&owner_token), None))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/approve"),
                    Some(&member_token),
                    None
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        for token in [&reader_token] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        &format!("{session_path}/approve"),
                        Some(token),
                        None,
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        &format!("{session_path}/revoke"),
                        Some(token),
                        None,
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/revoke"),
                    Some(&member_token),
                    None,
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "GET",
                    &format!("/v1/orgs/{other_org}/remote-desktop/sessions/{session_id}"),
                    Some(&other_token),
                    None
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/approve"),
                    Some(&owner_token),
                    None
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let approved: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(approved["state"], "approved");
        assert_eq!(approved["view_allowed"], true);
        assert_eq!(approved["input_allowed"], false);
        for token in [&member_token, &reader_token] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        &format!("{session_path}/control-grants"),
                        Some(token),
                        Some(json!({"lifetime_seconds":60})),
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        let grant_response = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{session_path}/control-grants"),
                Some(&owner_token),
                Some(json!({"lifetime_seconds":120})),
            ))
            .await
            .unwrap();
        assert_eq!(grant_response.status(), StatusCode::CREATED);
        let controlled: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(controlled["view_allowed"], true);
        assert_eq!(controlled["input_allowed"], true);
        let grant_id = controlled["control_grant"]["id"].as_str().unwrap();
        assert_eq!(
            controlled["control_grant"]["organization_id"],
            org.to_string()
        );
        assert_eq!(controlled["control_grant"]["task_id"], task_id.to_string());
        assert_eq!(controlled["control_grant"]["revision"], 1);
        for token in [&member_token, &reader_token] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        &format!("{session_path}/control-grants/{grant_id}/revoke"),
                        Some(token),
                        Some(json!({"expected_revision":1})),
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!(
                        "/v1/orgs/{other_org}/remote-desktop/sessions/{session_id}/control-grants/{grant_id}/revoke"
                    ),
                    Some(&other_token),
                    Some(json!({"expected_revision":1})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/control-grants/{grant_id}/revoke"),
                    Some(&owner_token),
                    Some(json!({"expected_revision":9})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/control-grants/{grant_id}/revoke"),
                    Some(&owner_token),
                    Some(json!({"expected_revision":1}))
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        let revoked: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(revoked["view_allowed"], true);
        assert_eq!(revoked["input_allowed"], false);
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/control-grants"),
                    Some(&owner_token),
                    Some(json!({"lifetime_seconds":60})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::CREATED
        );
        let replacement: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(replacement["input_allowed"], true);
        assert_ne!(replacement["control_grant"]["id"], grant_id);
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/control-grants/{grant_id}/revoke"),
                    Some(&owner_token),
                    Some(json!({"expected_revision":2})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let replacement_grant_id = replacement["control_grant"]["id"].as_str().unwrap();
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/control-grants/{replacement_grant_id}/revoke"),
                    Some(&owner_token),
                    Some(json!({"expected_revision":1})),
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        let replacement_revoked: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(replacement_revoked["view_allowed"], true);
        assert_eq!(replacement_revoked["input_allowed"], false);
        for token in [&member_token, &reader_token] {
            assert_eq!(
                app.clone()
                    .oneshot(request(
                        "POST",
                        &format!("{session_path}/revoke"),
                        Some(token),
                        None,
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{session_path}/revoke"),
                    Some(&owner_token),
                    None
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let ended: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(ended["state"], "revoked");
        assert_eq!(ended["view_allowed"], false);
        assert_eq!(ended["input_allowed"], false);
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("{nodes_path}/{node_id}/revoke"),
                    Some(&owner_token),
                    None,
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let disabled_node_session: Value = body(
            app.clone()
                .oneshot(request("GET", &session_path, Some(&member_token), None))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(disabled_node_session["state"], "revoked");
        assert_eq!(disabled_node_session["view_allowed"], false);
        assert_eq!(disabled_node_session["input_allowed"], false);
        assert_eq!(
            app.oneshot(request(
                "POST",
                &request_path,
                Some(&member_token),
                Some(json!({"task_id":task_id,"lifetime_seconds":300})),
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::FORBIDDEN
        );
    }
}
