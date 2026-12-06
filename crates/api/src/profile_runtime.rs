//! Owner-only provider connection checks and observable platform requirements for the UI.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::get,
};
use botbook_core::{DriverKind, Error, Uuid};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct RuntimeCapabilities {
    api_version: &'static str,
    sandbox_available: bool,
    unavailable_reason: Option<&'static str>,
    required_claude_version: &'static str,
    required_codex_version: &'static str,
    provider_tools_mode: &'static str,
    max_agents: usize,
}
#[derive(Serialize, ToSchema)]
pub struct ProfileRuntime {
    profile_id: Uuid,
    kind: DriverKind,
    sandbox_available: bool,
    execution_available: bool,
    requires_sandbox: bool,
    status_source: &'static str,
    logged_in: Option<bool>,
    subscription: Option<bool>,
    unavailable_reason: Option<&'static str>,
}
#[utoipa::path(get,path="/v1/orgs/{org}/runtime",params(("org"=Uuid,Path)),responses((status=200,body=RuntimeCapabilities),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn capabilities(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<RuntimeCapabilities>, ApiError> {
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    let available =
        state.runtime.sandbox_available() || botbook_drivers::k3s_cli_sandbox::is_available();
    Ok(Json(RuntimeCapabilities {
        api_version: "v1",
        sandbox_available: available,
        unavailable_reason: (!available).then_some("sandbox_unavailable"),
        required_claude_version: botbook_drivers::cli_runner::CLAUDE_VERSION,
        required_codex_version: botbook_drivers::cli_runner::CODEX_VERSION,
        provider_tools_mode: "claude_chat_codex_read_only",
        max_agents: botbook_core::MAX_ORGANIZATION_AGENTS,
    }))
}
#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/runtime",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=200,body=ProfileRuntime),(status=401),(status=403),(status=404),(status=429)),security(("bearer"=[])))]
pub(super) async fn status(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<ProfileRuntime>, ApiError> {
    let permit = state
        .cli_slots
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    let runtime = state.runtime;
    let root = state.store.root().to_path_buf();
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            let _permit = permit;
            let profile = db.owned_profile(&actor, id)?;
            let mut view = ProfileRuntime {
                profile_id: id,
                kind: profile.kind,
                sandbox_available: runtime.sandbox_available(),
                execution_available: profile.kind == DriverKind::Mock,
                requires_sandbox: matches!(
                    profile.kind,
                    DriverKind::ClaudeCli
                        | DriverKind::CodexCli
                        | DriverKind::AntigravityCli
                        | DriverKind::Acp
                ),
                status_source: if profile.kind == DriverKind::Mock {
                    "mock"
                } else {
                    "unavailable"
                },
                logged_in: None,
                subscription: None,
                unavailable_reason: None,
            };
            if profile.kind == DriverKind::Mock {
                return Ok(view);
            }
            if profile.kind == DriverKind::OpenAiEndpoint {
                view.status_source = "endpoint_configuration";
                if let Some(endpoint) = db.endpoint(&actor, id)? {
                    view.execution_available = endpoint.enabled;
                    if !endpoint.enabled {
                        view.unavailable_reason = Some("endpoint_disabled");
                    }
                } else {
                    view.unavailable_reason = Some("endpoint_not_configured");
                }
                return Ok(view);
            }
            if profile.kind == DriverKind::Acp {
                view.status_source = "fixed_acp_agent";
                view.execution_available = runtime.acp_available();
                if !runtime.acp_available() {
                    view.unavailable_reason = Some("trusted_acp_agent_unavailable");
                }
                return Ok(view);
            }
            if !runtime.sandbox_available() {
                if botbook_drivers::k3s_cli_sandbox::is_available()
                    && matches!(profile.kind, DriverKind::ClaudeCli | DriverKind::CodexCli)
                {
                    let paths = db.owned_profile_paths(&actor, id)?;
                    let logged = botbook_drivers::k3s_cli_sandbox::has_saved_credentials(
                        profile.kind,
                        &paths.home,
                        &paths.config,
                    );
                    view.sandbox_available = true;
                    view.status_source = "k3s_pod_sandbox";
                    view.logged_in = Some(logged);
                    view.subscription = Some(logged);
                    view.execution_available = logged;
                    if !logged {
                        view.unavailable_reason = Some("login_required");
                    } else if profile.kind == DriverKind::ClaudeCli && !profile.subscription_opt_in
                    {
                        // Same rule as the profile list: saved credentials do not replace consent.
                        view.execution_available = false;
                        view.unavailable_reason = Some("subscription_required");
                    }
                    return Ok(view);
                }
                view.unavailable_reason = Some("sandbox_unavailable");
                return Ok(view);
            }
            if profile.kind == DriverKind::ClaudeCli && !profile.subscription_opt_in {
                view.unavailable_reason = Some("subscription_required");
                return Ok(view);
            }
            let paths = db.owned_profile_paths(&actor, id)?;
            match runtime
                .runner(&root, &profile, paths.home, paths.config, paths.workspace)?
                .check_status()
            {
                Ok(status) => {
                    view.status_source = "isolated_cli_status";
                    view.logged_in = Some(status.logged_in);
                    view.subscription = Some(status.subscription);
                    view.execution_available = status.logged_in && status.subscription;
                    if !status.logged_in {
                        view.unavailable_reason = Some("provider_login_required");
                    } else if !status.subscription {
                        view.unavailable_reason = Some("subscription_required");
                    }
                }
                Err(_) => view.unavailable_reason = Some("driver_unavailable"),
            }
            Ok(view)
        })
        .await?,
    ))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/runtime", get(capabilities))
        .route("/v1/orgs/{org}/profiles/{profile}/runtime", get(status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::{Value, json};
    use tower::ServiceExt;
    #[tokio::test]
    async fn browser_can_distinguish_mock_ready_from_missing_sandbox_without_starting_provider() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let other = db
            .create_user(
                &owner,
                "admin",
                &Secret::new("admin test password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let profile = db
            .create_profile(&owner, "codex", DriverKind::CodexCli, false)
            .unwrap();
        let acp = db
            .create_profile(&owner, "acp", DriverKind::Acp, false)
            .unwrap();
        let mock = db
            .profiles(&owner)
            .unwrap()
            .into_iter()
            .find(|p| p.kind == DriverKind::Mock)
            .unwrap();
        let app = crate::router(store);
        let request = |path: String, token: &Secret| {
            Request::builder()
                .uri(path)
                .header("authorization", format!("Bearer {}", token.expose()))
                .body(Body::empty())
                .unwrap()
        };
        for (id, available, reason) in [
            (mock.id, true, Value::Null),
            (profile.id, false, json!("sandbox_unavailable")),
            (acp.id, false, json!("trusted_acp_agent_unavailable")),
        ] {
            let response = app
                .clone()
                .oneshot(request(
                    format!("/v1/orgs/{org}/profiles/{id}/runtime"),
                    &token,
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap())
                    .unwrap();
            assert_eq!(body["execution_available"], available);
            assert_eq!(body["unavailable_reason"], reason);
            assert_eq!(body["logged_in"], Value::Null);
            if id == acp.id {
                assert_eq!(body["status_source"], "fixed_acp_agent");
                assert_eq!(body["requires_sandbox"], true);
            }
        }
        assert_eq!(
            app.oneshot(request(
                format!("/v1/orgs/{org}/profiles/{}/runtime", profile.id),
                &other
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::FORBIDDEN
        );
        db.verify_audit().unwrap();
    }
}
