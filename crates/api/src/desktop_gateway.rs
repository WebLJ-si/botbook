//! Opening a desktop through Botbook's own port. A browser cannot send a bearer header when it
//! navigates or opens a socket, so an administrator exchanges their session for a short-lived
//! cookie limited to one desktop's path. The gateway asks here before it forwards anything.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use botbook_core::{Error, Secret, Uuid};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const COOKIE: &str = "botbook_desktop";
const LIFETIME: Duration = Duration::from_secs(8 * 60 * 60);
const MAX_TICKETS: usize = 256;

struct Ticket {
    org: Uuid,
    desktop: String,
    /// The session which asked; signing it out or revoking it ends the ticket too.
    session: Secret,
    expires: Instant,
}

fn tickets() -> &'static Mutex<HashMap<String, Ticket>> {
    static TICKETS: OnceLock<Mutex<HashMap<String, Ticket>>> = OnceLock::new();
    TICKETS.get_or_init(Default::default)
}

fn remember(value: String, ticket: Ticket) -> Result<(), Error> {
    let mut all = tickets().lock().map_err(|_| Error::Storage)?;
    let now = Instant::now();
    all.retain(|_, existing| existing.expires > now);
    if all.len() >= MAX_TICKETS {
        return Err(Error::RateLimited);
    }
    all.insert(value, ticket);
    Ok(())
}

fn cookie_value(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

#[utoipa::path(post,path="/v1/orgs/{org}/desktop-containers/{name}/ticket",params(("org"=Uuid,Path),("name"=String,Path)),responses((status=204,description="Sets a cookie for this desktop's path"),(status=401),(status=403),(status=429)),security(("bearer"=[])))]
pub(super) async fn ticket(
    State(state): State<ApiState>,
    Path((org, name)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let session = bearer(&headers)?;
    let kept = Secret::new(session.expose().to_owned());
    let desktop = name.clone();
    db(state.store, org, session, move |db, actor| {
        actor.admin()?;
        if !botbook_drivers::desktop_containers::owns_container_name(org, &desktop) {
            return Err(Error::Forbidden);
        }
        db.record_desktop_container_action(&actor, &desktop, "open")
    })
    .await?;
    let value = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    // Always `Secure`: a desktop needs HTTPS, and over plain HTTP the direct link is used.
    let cookie = format!(
        "{COOKIE}={value}; Path=/desktop/{name}/; HttpOnly; Secure; SameSite=Strict; Max-Age={}",
        LIFETIME.as_secs()
    );
    remember(
        value,
        Ticket {
            org,
            desktop: name,
            session: kept,
            expires: Instant::now() + LIFETIME,
        },
    )?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]))
}

/// Asked by the gateway for every desktop request and socket.
pub(super) async fn check(
    State(state): State<ApiState>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let found = {
        let all = tickets().lock().map_err(|_| Error::Storage)?;
        cookie_value(&headers).find_map(|value| {
            all.get(value)
                .filter(|t| t.desktop == name && t.expires > Instant::now())
                .map(|t| (t.org, Secret::new(t.session.expose().to_owned())))
        })
    };
    let (org, session) = found.ok_or(Error::Unauthorized)?;
    db(state.store, org, session, |_, actor| actor.admin()).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/desktop-containers/{name}/ticket",
            post(ticket),
        )
        .route("/desktop-auth/{name}", get(check))
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, http::StatusCode};
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn only_an_admins_cookie_opens_exactly_that_desktop_until_sign_out() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Desk", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member = db
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let app = crate::router(store);
        let name = format!("botbook-desktop-{}-abc123", org.simple());
        let ticket = |name: &str, bearer: &str| {
            let request = Request::post(format!("/v1/orgs/{org}/desktop-containers/{name}/ticket"))
                .header("authorization", format!("Bearer {bearer}"));
            app.clone().oneshot(request.body(Body::empty()).unwrap())
        };
        let check = |name: &str, cookie: Option<&str>| {
            let mut request = Request::get(format!("/desktop-auth/{name}"));
            if let Some(cookie) = cookie {
                request = request.header("cookie", format!("other=1; {cookie}"));
            }
            app.clone().oneshot(request.body(Body::empty()).unwrap())
        };
        assert_eq!(
            ticket(&name, member.expose()).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            ticket("botbook-desktop-foreign", token.expose())
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let before = db.verify_audit().unwrap();
        let granted = ticket(&name, token.expose()).await.unwrap();
        assert_eq!(granted.status(), StatusCode::NO_CONTENT);
        assert!(db.verify_audit().unwrap() > before);
        let set = granted.headers()["set-cookie"].to_str().unwrap().to_owned();
        for part in ["HttpOnly", "Secure", "SameSite=Strict"] {
            assert!(set.contains(part), "{part}");
        }
        assert!(set.contains(&format!("Path=/desktop/{name}/")));
        let cookie = set.split(';').next().unwrap();
        assert_eq!(
            check(&name, Some(cookie)).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        for (name, cookie) in [
            (name.as_str(), None),
            (name.as_str(), Some("botbook_desktop=guess")),
            ("botbook-desktop-other", Some(cookie)),
        ] {
            assert_eq!(
                check(name, cookie).await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
        }
        db.revoke_token(&owner, owner.token_id).unwrap();
        assert_ne!(
            check(&name, Some(cookie)).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
    }
}
