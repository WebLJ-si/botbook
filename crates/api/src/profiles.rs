use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{Agent, DriverKind, Error, Profile, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct ProfileView {
    profile: Profile,
    execution_available: Option<bool>,
    unavailable_reason: Option<String>,
}
fn resolve_view(
    db: &botbook_store::OrgStore,
    actor: &botbook_core::Principal,
    runtime: &botbook_drivers::runtime::CliRuntime,
    profile: Profile,
) -> ProfileView {
    match profile.kind {
        DriverKind::Mock => ProfileView {
            profile,
            execution_available: Some(true),
            unavailable_reason: None,
        },
        DriverKind::OpenAiEndpoint => match db.endpoint(actor, profile.id) {
            Ok(Some(ep)) if ep.enabled => ProfileView {
                profile,
                execution_available: Some(true),
                unavailable_reason: None,
            },
            Ok(Some(_)) => ProfileView {
                profile,
                execution_available: Some(false),
                unavailable_reason: Some("endpoint_disabled".into()),
            },
            Ok(None) => ProfileView {
                profile,
                execution_available: Some(false),
                unavailable_reason: Some("endpoint_not_configured".into()),
            },
            Err(_) => ProfileView {
                profile,
                execution_available: None,
                unavailable_reason: Some("runtime_check_required".into()),
            },
        },
        DriverKind::Acp => {
            let avail = runtime.acp_available();
            ProfileView {
                profile,
                execution_available: Some(avail),
                unavailable_reason: (!avail).then(|| "trusted_acp_agent_unavailable".into()),
            }
        }
        DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli => {
            let k3s_ok = !runtime.sandbox_available()
                && botbook_drivers::k3s_cli_sandbox::is_available()
                && matches!(
                    profile.kind,
                    DriverKind::ClaudeCli | DriverKind::CodexCli | DriverKind::AntigravityCli
                );
            let sandbox_ok = runtime.sandbox_available() || k3s_ok;
            if !sandbox_ok {
                return ProfileView {
                    profile,
                    execution_available: Some(false),
                    unavailable_reason: Some("sandbox_unavailable".into()),
                };
            }
            if let Ok(paths) = db.owned_profile_paths(actor, profile.id) {
                let logged = botbook_drivers::k3s_cli_sandbox::has_saved_credentials(
                    profile.kind,
                    &paths.home,
                    &paths.config,
                );
                if logged {
                    if profile.kind == DriverKind::ClaudeCli && !profile.subscription_opt_in {
                        return ProfileView {
                            profile,
                            execution_available: Some(false),
                            unavailable_reason: Some("subscription_required".into()),
                        };
                    }
                    return ProfileView {
                        profile,
                        execution_available: Some(true),
                        unavailable_reason: None,
                    };
                }
                if k3s_ok {
                    return ProfileView {
                        profile,
                        execution_available: Some(false),
                        unavailable_reason: Some("login_required".into()),
                    };
                }
            }
            ProfileView {
                profile,
                execution_available: None,
                unavailable_reason: Some("runtime_check_required".into()),
            }
        }
    }
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProfile {
    name: String,
    kind: DriverKind,
    #[serde(default)]
    subscription_opt_in: bool,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAgent {
    name: String,
    profile_id: Uuid,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Rebind {
    profile_id: Uuid,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    subscription_opt_in: bool,
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/consent",params(("org"=Uuid,Path),("profile"=Uuid,Path)),request_body=Consent,responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn consent(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Consent>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_profile_consent(&actor, profile, body.subscription_opt_in)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/profiles",params(("org"=Uuid,Path)),responses((status=200,body=Vec<ProfileView>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn profiles(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<ProfileView>>, ApiError> {
    let runtime = state.runtime;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            let list = db.profiles(&actor)?;
            Ok(list
                .into_iter()
                .map(|p| resolve_view(db, &actor, &runtime, p))
                .collect())
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/profiles",params(("org"=Uuid,Path)),request_body=CreateProfile,responses((status=201,body=ProfileView),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_profile(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateProfile>, JsonRejection>,
) -> Result<(StatusCode, Json<ProfileView>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let runtime = state.runtime;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        let profile = db.create_profile(&actor, &body.name, body.kind, body.subscription_opt_in)?;
        Ok(resolve_view(db, &actor, &runtime, profile))
    })
    .await?;
    Ok((StatusCode::CREATED, Json(view)))
}
#[utoipa::path(get,path="/v1/orgs/{org}/agents",params(("org"=Uuid,Path)),responses((status=200,body=Vec<Agent>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn agents(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<Agent>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.agents(&actor)
        })
        .await?,
    ))
}
#[utoipa::path(post,path="/v1/orgs/{org}/agents",params(("org"=Uuid,Path)),request_body=CreateAgent,responses((status=201,body=Agent),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create_agent(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateAgent>, JsonRejection>,
) -> Result<(StatusCode, Json<Agent>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let agent = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_agent(&actor, &body.name, body.profile_id)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(agent)))
}
#[utoipa::path(post,path="/v1/orgs/{org}/agents/{agent}/profile",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=Rebind,responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn rebind(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<Rebind>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.rebind_agent(&actor, agent, body.profile_id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoveAgent {
    /// The agent's exact name, typed again.
    confirm_name: String,
}

#[utoipa::path(post,path="/v1/orgs/{org}/agents/{agent}/remove",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=RemoveAgent,responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<RemoveAgent>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.remove_agent(&actor, agent, &body.confirm_name)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/profiles",
            get(profiles).post(create_profile),
        )
        .route("/v1/orgs/{org}/agents", get(agents).post(create_agent))
        .route("/v1/orgs/{org}/profiles/{profile}/consent", post(consent))
        .route("/v1/orgs/{org}/agents/{agent}/profile", post(rebind))
        .route("/v1/orgs/{org}/agents/{agent}/remove", post(remove))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret, endpoint::EndpointSource};
    use botbook_store::{Store, endpoints::EndpointUpdate};
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn profile_listing_persists_real_endpoint_availability_for_owner_and_member() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, owner_tok) = store
            .bootstrap("Test", "owner", &Secret::new("owner test password".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_tok).unwrap();
        let member = db
            .create_user(
                &owner,
                "member",
                &Secret::new("member test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let ep_prof = db
            .create_profile(&owner, "Ollama Local", DriverKind::OpenAiEndpoint, false)
            .unwrap();
        db.set_endpoint(
            &owner,
            ep_prof.id,
            &EndpointUpdate {
                origin: "http://127.0.0.1:11434".into(),
                model: "qwen3-coder:30b".into(),
                source: EndpointSource::Local,
                api_key: None,
                api_key_opt_in: false,
                enabled: true,
                expected_revision: 0,
            },
        )
        .unwrap();

        let app = crate::router(store);
        for (tok, is_owner) in [(&owner_tok, true), (&member, false)] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/v1/orgs/{org}/profiles"))
                        .header("authorization", format!("Bearer {}", tok.expose()))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            let list: Vec<Value> =
                serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap();
            let found = list
                .iter()
                .find(|v| v["profile"]["id"] == ep_prof.id.to_string())
                .unwrap();
            if is_owner {
                assert_eq!(found["execution_available"], true);
                assert!(found["unavailable_reason"].is_null());
            } else {
                assert!(found["execution_available"].is_null());
                assert_eq!(found["unavailable_reason"], "runtime_check_required");
            }
        }
    }
}
