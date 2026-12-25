//! Owner-bound provider onboarding. Only authorization challenges, never CLI transcripts, leave API.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use botbook_core::{DriverKind, Error, Secret, Uuid, log};
use botbook_drivers::{
    cli_connections::{ConnectionState, ConnectionView},
    k3s_cli_sandbox,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use utoipa::ToSchema;

#[derive(Clone)]
struct K3sLoginSession {
    org: Uuid,
    user: Uuid,
    profile: Uuid,
    provider: DriverKind,
    pod_name: Option<String>,
    log_path: Option<PathBuf>,
    config_dir: PathBuf,
    home_dir: PathBuf,
    expires_at: u64,
    code_sent_at: Option<u64>,
}

/// A profile has one sign-in at a time; an earlier one only wastes a pod and confuses the user.
fn discard_profile_logins(org: Uuid, profile: Uuid) {
    let replaced: Vec<K3sLoginSession> = match k3s_sessions().lock() {
        Ok(mut map) => {
            let ids: Vec<Uuid> = map
                .iter()
                .filter(|(_, s)| s.org == org && s.profile == profile)
                .map(|(id, _)| *id)
                .collect();
            ids.iter().filter_map(|id| map.remove(id)).collect()
        }
        Err(_) => return,
    };
    for session in replaced {
        k3s_cli_sandbox::discard_login(session.pod_name.as_deref(), session.log_path.as_deref());
    }
}

/// How long the provider may take to accept a submitted code before the sign-in is given up.
const CODE_EXCHANGE_SECONDS: u64 = 90;

fn claude_login_state(
    phase: Option<&str>,
    signed_in: bool,
    has_url: bool,
    code_age: Option<u64>,
) -> ConnectionState {
    match (phase, code_age) {
        (Some("Succeeded"), _) if signed_in => ConnectionState::Completed,
        (Some("Succeeded" | "Failed"), _) => ConnectionState::Failed,
        (_, Some(age)) if age > CODE_EXCHANGE_SECONDS => ConnectionState::Failed,
        (_, Some(_)) => ConnectionState::Exchanging,
        _ if has_url => ConnectionState::Waiting,
        _ => ConnectionState::Starting,
    }
}

fn k3s_sessions() -> &'static Mutex<HashMap<Uuid, K3sLoginSession>> {
    static STORE: OnceLock<Mutex<HashMap<Uuid, K3sLoginSession>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Serialize, ToSchema)]
pub struct Connection {
    id: Uuid,
    profile_id: Uuid,
    provider: DriverKind,
    state: String,
    expires_at: u64,
    auth_url: Option<String>,
    user_code: Option<String>,
    error: Option<String>,
    detail: Option<String>,
}
impl From<ConnectionView> for Connection {
    fn from(view: ConnectionView) -> Self {
        let state = match view.state {
            ConnectionState::Starting => "starting",
            ConnectionState::Waiting => "waiting",
            ConnectionState::Exchanging => "exchanging",
            ConnectionState::Completed => "completed",
            ConnectionState::Failed => "failed",
            ConnectionState::Cancelled => "cancelled",
            ConnectionState::Expired => "expired",
        };
        Self {
            id: view.id,
            profile_id: view.profile_id,
            provider: view.provider,
            state: state.into(),
            expires_at: view.expires_at,
            auth_url: view.auth_url,
            user_code: view.user_code,
            error: view.error.map(str::to_owned),
            detail: view.detail,
        }
    }
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SubmitCode {
    #[schema(value_type=String,format=Password,write_only)]
    code: Secret,
}
fn response(status: StatusCode, view: ConnectionView) -> Response {
    (
        status,
        [("cache-control", "no-store")],
        Json(Connection::from(view)),
    )
        .into_response()
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/connections",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=201,body=Connection),(status=400),(status=401),(status=403),(status=409),(status=503)),security(("bearer"=[])))]
pub(super) async fn start(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let manager = state.connections;
    let runtime = state.runtime;
    let root = state.store.root().to_path_buf();
    let slots = state.cli_slots;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        let _permit = slots.try_acquire_owned().map_err(|_| Error::RateLimited)?;
        let metadata = db.owned_profile(&actor, profile)?;
        if !matches!(
            metadata.kind,
            DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli
        ) {
            return Err(Error::InvalidInput);
        }
        let paths = db.owned_profile_paths(&actor, profile)?;
        if !runtime.sandbox_available() && k3s_cli_sandbox::is_available() {
            db.record_profile_connection(&actor, profile, "profile.connection_requested")?;
            let id = Uuid::new_v4();
            let expires_at = now_secs() + 600;
            discard_profile_logins(org, profile);
            if metadata.kind == DriverKind::CodexCli {
                let (pod_name, log_path) =
                    k3s_cli_sandbox::start_codex_device_login(org, profile, &paths.workspace)?;
                if let Ok(mut map) = k3s_sessions().lock() {
                    map.insert(
                        id,
                        K3sLoginSession {
                            org,
                            user: actor.user_id,
                            profile,
                            provider: DriverKind::CodexCli,
                            pod_name: Some(pod_name),
                            log_path: Some(log_path),
                            config_dir: paths.config,
                            home_dir: paths.home,
                            expires_at,
                            code_sent_at: None,
                        },
                    );
                }
                return Ok(ConnectionView {
                    id,
                    profile_id: profile,
                    provider: DriverKind::CodexCli,
                    state: ConnectionState::Starting,
                    expires_at,
                    auth_url: None,
                    user_code: None,
                    error: None,
                    detail: None,
                });
            }
            if metadata.kind == DriverKind::ClaudeCli {
                let (pod_name, log_path) =
                    k3s_cli_sandbox::start_claude_login(org, profile, &paths.workspace)?;
                if let Ok(mut map) = k3s_sessions().lock() {
                    map.insert(
                        id,
                        K3sLoginSession {
                            org,
                            user: actor.user_id,
                            profile,
                            provider: DriverKind::ClaudeCli,
                            pod_name: Some(pod_name),
                            log_path: Some(log_path),
                            config_dir: paths.config,
                            home_dir: paths.home,
                            expires_at,
                            code_sent_at: None,
                        },
                    );
                }
                return Ok(ConnectionView {
                    id,
                    profile_id: profile,
                    provider: DriverKind::ClaudeCli,
                    state: ConnectionState::Starting,
                    expires_at,
                    auth_url: None,
                    user_code: None,
                    error: None,
                    detail: None,
                });
            }
        }
        let runner = runtime.runner(&root, &metadata, paths.home, paths.config, paths.workspace)?;
        db.record_profile_connection(&actor, profile, "profile.connection_requested")?;
        manager.start(org, actor.user_id, profile, runner)
    })
    .await?;
    Ok(response(StatusCode::CREATED, view))
}
#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/connections/{connection}",params(("org"=Uuid,Path),("profile"=Uuid,Path),("connection"=Uuid,Path)),responses((status=200,body=Connection),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn view(
    State(state): State<ApiState>,
    Path((org, profile, connection)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let manager = state.connections;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        let k3s_entry = k3s_sessions()
            .lock()
            .ok()
            .and_then(|m| m.get(&connection).cloned())
            .filter(|s| s.org == org && s.user == actor.user_id && s.profile == profile);
        if let Some(sess) = k3s_entry {
            if sess.expires_at <= now_secs() {
                k3s_cli_sandbox::discard_login(sess.pod_name.as_deref(), sess.log_path.as_deref());
                if let Ok(mut map) = k3s_sessions().lock() {
                    map.remove(&connection);
                }
                return Ok(ConnectionView {
                    id: connection,
                    profile_id: profile,
                    provider: sess.provider,
                    state: ConnectionState::Expired,
                    expires_at: sess.expires_at,
                    auth_url: None,
                    user_code: None,
                    error: None,
                    detail: None,
                });
            }

            if sess.provider == DriverKind::ClaudeCli
                && let (Some(pod), Some(log_path)) = (&sess.pod_name, &sess.log_path)
            {
                let (url, phase, reason) = k3s_cli_sandbox::poll_claude_login(pod, log_path);
                let st = claude_login_state(
                    phase.as_deref(),
                    sess.config_dir.join(".credentials.json").is_file(),
                    url.is_some(),
                    sess.code_sent_at
                        .map(|sent| now_secs().saturating_sub(sent)),
                );
                let detail = match st {
                    ConnectionState::Failed => k3s_cli_sandbox::login_failure(log_path).or(reason),
                    ConnectionState::Starting => reason,
                    _ => None,
                };
                if matches!(st, ConnectionState::Completed | ConnectionState::Failed) {
                    if st == ConnectionState::Completed {
                        k3s_cli_sandbox::forget_claude_token(&sess.config_dir)?;
                    }
                    log::emit(
                        log::Level::Info,
                        "provider_login_finished",
                        serde_json::json!({
                            "profile_id": profile,
                            "signed_in": st == ConnectionState::Completed,
                            "phase": phase,
                            "detail": detail,
                        }),
                    );
                    k3s_cli_sandbox::discard_login(Some(pod), Some(log_path));
                    if let Ok(mut map) = k3s_sessions().lock() {
                        map.remove(&connection);
                    }
                }
                return Ok(ConnectionView {
                    id: connection,
                    profile_id: profile,
                    provider: DriverKind::ClaudeCli,
                    state: st,
                    expires_at: sess.expires_at,
                    auth_url: url.filter(|_| st == ConnectionState::Waiting),
                    user_code: None,
                    error: (st == ConnectionState::Failed).then_some("claude_login_failed"),
                    detail,
                });
            }
            // A pasted subscription token has replaced the sign-in pod.
            if sess.provider == DriverKind::ClaudeCli {
                let done = k3s_cli_sandbox::has_saved_credentials(
                    sess.provider,
                    &sess.home_dir,
                    &sess.config_dir,
                );
                return Ok(ConnectionView {
                    id: connection,
                    profile_id: profile,
                    provider: sess.provider,
                    state: if done {
                        ConnectionState::Completed
                    } else {
                        ConnectionState::Waiting
                    },
                    expires_at: sess.expires_at,
                    auth_url: (!done).then(|| "claude-setup-token".to_owned()),
                    user_code: None,
                    error: None,
                    detail: None,
                });
            }
            // Only the login pod knows whether this sign-in succeeded: files of an earlier one
            // may still be there.
            if let (Some(pod), Some(log_path)) = (&sess.pod_name, &sess.log_path) {
                let (url, code, phase) = k3s_cli_sandbox::poll_codex_device_login(pod, log_path);
                let st = match phase.as_deref() {
                    Some("Succeeded") => ConnectionState::Completed,
                    Some("Failed") => ConnectionState::Failed,
                    _ if url.is_some() || code.is_some() => ConnectionState::Waiting,
                    _ => ConnectionState::Starting,
                };
                if matches!(st, ConnectionState::Completed | ConnectionState::Failed) {
                    k3s_cli_sandbox::discard_login(Some(pod), Some(log_path));
                    if let Ok(mut map) = k3s_sessions().lock() {
                        map.remove(&connection);
                    }
                }
                return Ok(ConnectionView {
                    id: connection,
                    profile_id: profile,
                    provider: DriverKind::CodexCli,
                    state: st,
                    expires_at: sess.expires_at,
                    auth_url: url.filter(|_| st == ConnectionState::Waiting),
                    user_code: code.filter(|_| st == ConnectionState::Waiting),
                    error: (st == ConnectionState::Failed).then_some("codex_login_failed"),
                    detail: None,
                });
            }
        }
        manager.view(org, actor.user_id, profile, connection)
    })
    .await?;
    Ok(response(StatusCode::OK, view))
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/connections/{connection}/code",params(("org"=Uuid,Path),("profile"=Uuid,Path),("connection"=Uuid,Path)),request_body=SubmitCode,responses((status=200,body=Connection),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn code(
    State(state): State<ApiState>,
    Path((org, profile, connection)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SubmitCode>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let manager = state.connections;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        let k3s_entry = k3s_sessions()
            .lock()
            .ok()
            .and_then(|m| m.get(&connection).cloned())
            .filter(|s| s.org == org && s.user == actor.user_id && s.profile == profile);
        if let Some(sess) = k3s_entry {
            if sess.expires_at <= now_secs() {
                return Err(Error::Conflict);
            }
            db.record_profile_connection(&actor, profile, "profile.connection_code_submitted")?;

            match sess.provider {
                // Anything else is the code from the sign-in page, for the waiting login pod.
                DriverKind::ClaudeCli if !body.code.expose().trim().starts_with("sk-") => {
                    let log_path = sess.log_path.as_deref().ok_or(Error::Conflict)?;
                    k3s_cli_sandbox::submit_claude_login_code(log_path, &body.code)?;
                    if let Ok(mut map) = k3s_sessions().lock()
                        && let Some(entry) = map.get_mut(&connection)
                    {
                        entry.code_sent_at = Some(now_secs());
                    }
                    db.set_profile_consent(&actor, profile, true)?;
                    return Ok(ConnectionView {
                        id: connection,
                        profile_id: profile,
                        provider: DriverKind::ClaudeCli,
                        state: ConnectionState::Exchanging,
                        expires_at: sess.expires_at,
                        auth_url: None,
                        user_code: None,
                        error: None,
                        detail: None,
                    });
                }
                DriverKind::ClaudeCli => {
                    k3s_cli_sandbox::save_claude_token(&sess.config_dir, &body.code)?;
                    db.set_profile_consent(&actor, profile, true)?;
                    if let Some(pod) = &sess.pod_name {
                        k3s_cli_sandbox::delete_pod(pod);
                    }
                    if let Ok(mut map) = k3s_sessions().lock()
                        && let Some(entry) = map.get_mut(&connection)
                    {
                        entry.pod_name = None;
                    }
                    return Ok(ConnectionView {
                        id: connection,
                        profile_id: profile,
                        provider: DriverKind::ClaudeCli,
                        state: ConnectionState::Completed,
                        expires_at: sess.expires_at,
                        auth_url: None,
                        user_code: None,
                        error: None,
                        detail: None,
                    });
                }
                // Codex signs in only with its device code; a pasted key would bill the API.
                DriverKind::CodexCli => return Err(Error::InvalidInput),
                _ => {}
            }
        }
        // Check exact session scope before recording a requested side effect.
        manager.view(org, actor.user_id, profile, connection)?;
        db.record_profile_connection(&actor, profile, "profile.connection_code_submitted")?;
        manager.submit(org, actor.user_id, profile, connection, &body.code)
    })
    .await?;
    Ok(response(StatusCode::OK, view))
}
#[utoipa::path(delete,path="/v1/orgs/{org}/profiles/{profile}/connections/{connection}",params(("org"=Uuid,Path),("profile"=Uuid,Path),("connection"=Uuid,Path)),responses((status=200,body=Connection),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn cancel(
    State(state): State<ApiState>,
    Path((org, profile, connection)): Path<(Uuid, Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let manager = state.connections;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        let removed = k3s_sessions().lock().ok().and_then(|mut m| {
            let matches = m
                .get(&connection)
                .is_some_and(|s| s.org == org && s.user == actor.user_id && s.profile == profile);
            if matches { m.remove(&connection) } else { None }
        });
        if let Some(sess) = removed {
            k3s_cli_sandbox::discard_login(sess.pod_name.as_deref(), sess.log_path.as_deref());
            db.record_profile_connection(&actor, profile, "profile.connection_cancel_requested")?;
            return Ok(ConnectionView {
                id: connection,
                profile_id: profile,
                provider: sess.provider,
                state: ConnectionState::Cancelled,
                expires_at: sess.expires_at,
                auth_url: None,
                user_code: None,
                error: None,
                detail: None,
            });
        }
        manager.view(org, actor.user_id, profile, connection)?;
        db.record_profile_connection(&actor, profile, "profile.connection_cancel_requested")?;
        manager.cancel(org, actor.user_id, profile, connection)
    })
    .await?;
    Ok(response(StatusCode::OK, view))
}
pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/profiles/{profile}/connections", post(start))
        .route(
            "/v1/orgs/{org}/profiles/{profile}/connections/{connection}",
            axum::routing::get(view).delete(cancel),
        )
        .route(
            "/v1/orgs/{org}/profiles/{profile}/connections/{connection}/code",
            post(code),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_sign_in_never_waits_forever_for_a_submitted_code() {
        use ConnectionState::*;
        let state = claude_login_state;
        assert_eq!(state(Some("Pending"), false, false, None), Starting);
        assert_eq!(state(Some("Running"), false, true, None), Waiting);
        assert_eq!(state(Some("Running"), false, true, Some(5)), Exchanging);
        assert_eq!(
            state(
                Some("Running"),
                false,
                true,
                Some(CODE_EXCHANGE_SECONDS + 1)
            ),
            Failed
        );
        assert_eq!(state(Some("Succeeded"), true, true, Some(500)), Completed);
        assert_eq!(state(Some("Succeeded"), false, true, Some(1)), Failed);
    }
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_core::{Role, Scope};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn only_the_new_sign_in_completes_a_connection_and_billed_keys_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Again", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let app = crate::router(store);
        for (name, kind, billed) in [
            (
                "codex",
                DriverKind::CodexCli,
                "sk-proj-billed-key-value-123456",
            ),
            (
                "claude",
                DriverKind::ClaudeCli,
                "sk-ant-api03-billed-key-123456",
            ),
        ] {
            let profile = db.create_profile(&actor, name, kind, false).unwrap();
            let paths = db.owned_profile_paths(&actor, profile.id).unwrap();
            let connection = Uuid::new_v4();
            super::k3s_sessions().lock().unwrap().insert(
                connection,
                super::K3sLoginSession {
                    org,
                    user: actor.user_id,
                    profile: profile.id,
                    provider: kind,
                    pod_name: Some("botbook-login-test".into()),
                    log_path: Some(paths.workspace.join(".botbook_login_test.log")),
                    config_dir: paths.config.clone(),
                    home_dir: paths.home,
                    expires_at: super::now_secs() + 600,
                    code_sent_at: None,
                },
            );
            // Left behind by an earlier, expired sign-in.
            std::fs::write(paths.config.join("auth.json"), "{}").unwrap();
            let path = format!(
                "/v1/orgs/{org}/profiles/{}/connections/{connection}",
                profile.id
            );
            let request = |builder: axum::http::request::Builder, body: Body| {
                builder
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(body)
                    .unwrap()
            };
            let seen = app
                .clone()
                .oneshot(request(Request::get(&path), Body::empty()))
                .await
                .unwrap();
            let seen = to_bytes(seen.into_body(), 4096).await.unwrap();
            let seen: serde_json::Value = serde_json::from_slice(&seen).unwrap();
            assert_eq!(seen["state"], "starting", "{name}");
            let sent = app
                .clone()
                .oneshot(request(
                    Request::post(format!("{path}/code")),
                    Body::from(serde_json::json!({ "code": billed }).to_string()),
                ))
                .await
                .unwrap();
            assert_eq!(sent.status(), StatusCode::BAD_REQUEST, "{name}");
            for saved in [".openai_api_key", ".claude_token"] {
                assert!(!paths.config.join(saved).exists());
            }
            super::k3s_sessions().lock().unwrap().remove(&connection);
        }
    }
    #[tokio::test]
    async fn expired_k3s_login_cannot_write_credentials_or_enable_subscription() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Expired",
                "owner",
                &Secret::new("owner password 123".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(&actor, "expired-cli", DriverKind::ClaudeCli, false)
            .unwrap();
        let paths = db.owned_profile_paths(&actor, profile.id).unwrap();
        let connection = Uuid::new_v4();
        super::k3s_sessions().lock().unwrap().insert(
            connection,
            super::K3sLoginSession {
                org,
                user: actor.user_id,
                profile: profile.id,
                provider: DriverKind::ClaudeCli,
                pod_name: None,
                log_path: None,
                config_dir: paths.config.clone(),
                home_dir: paths.home,
                expires_at: 0,
                code_sent_at: None,
            },
        );
        let before = db.verify_audit().unwrap();
        let app = crate::router(store);
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!(
                        "/v1/orgs/{org}/profiles/{}/connections/{connection}/code",
                        profile.id
                    ))
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"sk-ant-oat01-fixture-expired-token-value"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert!(!paths.config.join(".claude_token").exists());
        assert!(
            !db.owned_profile(&actor, profile.id)
                .unwrap()
                .subscription_opt_in
        );
        assert_eq!(db.verify_audit().unwrap(), before);
        super::k3s_sessions().lock().unwrap().remove(&connection);
    }

    #[tokio::test]
    async fn connection_routes_enforce_owner_and_report_actual_unavailable_platform() {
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
            .create_profile(&owner, "personal", DriverKind::CodexCli, false)
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/profiles/{}/connections", profile.id);
        let req = |token: &Secret| {
            Request::builder()
                .method("POST")
                .uri(&path)
                .header("authorization", format!("Bearer {}", token.expose()))
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            app.clone().oneshot(req(&other)).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        let response = app.oneshot(req(&token)).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let body = to_bytes(response.into_body(), 65536).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"],
            "sandbox_unavailable"
        );
        assert!(!std::str::from_utf8(&body).unwrap().contains(token.expose()));
    }
}
