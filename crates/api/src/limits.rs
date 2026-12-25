//! Provider subscription limits, read through the profile's own CLI and kept in memory only.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::get,
};
use botbook_core::{DriverKind, Error, Uuid};
use botbook_drivers::{k3s_cli_sandbox, limits::LimitsReport, limits::LimitsState};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Serialize)]
pub struct ProfileLimits {
    /// Unix seconds of the last read; absent until someone asked for one.
    observed_at: Option<u64>,
    report: Option<LimitsReport>,
}

type Cache = Mutex<HashMap<(Uuid, Uuid), ProfileLimits>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn cached(org: Uuid, profile: Uuid) -> ProfileLimits {
    cache()
        .lock()
        .ok()
        .and_then(|map| map.get(&(org, profile)).cloned())
        .unwrap_or(ProfileLimits {
            observed_at: None,
            report: None,
        })
}

#[utoipa::path(get,path="/v1/orgs/{org}/profiles/{profile}/limits",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=200,description="Last read provider limits, in percent"),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn read(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<ProfileLimits>, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.owned_profile(&actor, profile)?;
        Ok(())
    })
    .await?;
    Ok(Json(cached(org, profile)))
}

#[utoipa::path(post,path="/v1/orgs/{org}/profiles/{profile}/limits",params(("org"=Uuid,Path),("profile"=Uuid,Path)),responses((status=200,description="Limits just read from the provider CLI"),(status=400),(status=401),(status=403),(status=404),(status=429),(status=503)),security(("bearer"=[])))]
pub(super) async fn refresh(
    State(state): State<ApiState>,
    Path((org, profile)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<ProfileLimits>, ApiError> {
    let sandboxed = state.runtime.sandbox_available();
    let recorded = state.store.clone();
    let slots = state.cli_slots.clone();
    let (kind, paths, permit) = db(state.store, org, bearer(&headers)?, move |db, actor| {
        // Slot is taken only after the caller is authenticated and owns the profile.
        let metadata = db.owned_profile(&actor, profile)?;
        if !matches!(metadata.kind, DriverKind::ClaudeCli | DriverKind::CodexCli) {
            return Err(Error::InvalidInput);
        }
        let permit = slots.try_acquire_owned().map_err(|_| Error::RateLimited)?;
        let paths = db.owned_profile_paths(&actor, profile)?;
        db.record_profile_connection(&actor, profile, "profile.limits_requested")?;
        Ok((metadata.kind, paths, permit))
    })
    .await?;
    let report = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        // shortcut: only the k3s pod runtime is wired up; add the Landlock runner when a host uses it.
        if sandboxed || !k3s_cli_sandbox::is_available() {
            return Ok(LimitsReport::empty(LimitsState::Unavailable));
        }
        k3s_cli_sandbox::read_limits(org, profile, kind, &paths.config, &paths.workspace)
    })
    .await
    .map_err(|_| Error::DriverUnavailable)??;
    let value = ProfileLimits {
        observed_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|elapsed| elapsed.as_secs()),
        report: Some(report),
    };
    // Usage rules read the stored percent, so a refresh by hand counts for them too.
    if let Some(percent) = value.report.as_ref().and_then(LimitsReport::used_percent) {
        let store = recorded;
        let reservation = store.api_operation()?;
        tokio::task::spawn_blocking(move || {
            let _reservation = reservation;
            store.open(org)?.record_account_percent(profile, percent)
        })
        .await
        .map_err(|_| Error::Storage)??;
    }
    if let Ok(mut map) = cache().lock() {
        map.insert((org, profile), value.clone());
    }
    Ok(Json(value))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route(
        "/v1/orgs/{org}/profiles/{profile}/limits",
        get(read).post(refresh),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request, http::StatusCode};
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn limits_are_owner_only_and_a_refresh_is_audited() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Limits", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        db.create_user(
            &owner,
            "admin",
            &Secret::new("admin password 123".into()),
            Role::Admin,
            Scope::Admin,
        )
        .unwrap();
        let other = db
            .login("admin", &Secret::new("admin password 123".into()))
            .unwrap();
        let profile = db
            .create_profile(&owner, "claude", DriverKind::ClaudeCli, true)
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/profiles/{}/limits", profile.id);
        let call = |method: &str, token: Option<&str>| {
            let mut request = Request::builder().method(method).uri(&path);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            app.clone().oneshot(request.body(Body::empty()).unwrap())
        };
        assert_eq!(
            call("GET", None).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call("POST", None).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call("GET", Some(token.expose())).await.unwrap().status(),
            StatusCode::OK
        );
        let before = db.verify_audit().unwrap();
        assert_eq!(
            call("POST", Some(token.expose())).await.unwrap().status(),
            StatusCode::OK
        );
        assert!(db.verify_audit().unwrap() > before);
        // Another admin does not own the profile and so cannot read or refresh its limits.
        for method in ["GET", "POST"] {
            assert_eq!(
                call(method, Some(other.token.expose()))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
    }
}
