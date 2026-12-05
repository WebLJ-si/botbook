//! Opening a desktop through Botbook's own port. A browser cannot send a bearer header when it
//! navigates or opens a socket, so an administrator exchanges their session for a short-lived
//! cookie limited to one desktop's path. The gateway asks here before it forwards anything.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use botbook_core::{
    Error, Secret, Uuid,
    log::{self, Level},
};
use serde_json::json;
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const COOKIE: &str = "botbook_desktop";
const LIFETIME: Duration = Duration::from_secs(8 * 60 * 60);
const MAX_TICKETS: usize = 256;
/// Tells the gateway where to forward an accepted request.
const UPSTREAM: &str = "x-botbook-desktop";
/// The desktop's own sign-in, which the gateway presents in the visitor's place.
const UPSTREAM_SIGN_IN: &str = "x-botbook-desktop-auth";

struct Ticket {
    org: Uuid,
    desktop: String,
    /// The session which asked; signing it out or revoking it ends the ticket too.
    session: Secret,
    expires: Instant,
    /// Where the desktop listens inside the cluster, looked up when the ticket is issued.
    upstream: Option<String>,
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

/// A removed desktop's cluster address may be given to another service, so its tickets end with it.
pub(super) fn forget(desktop: &str) {
    if let Ok(mut all) = tickets().lock() {
        all.retain(|_, ticket| ticket.desktop != desktop);
    }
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
    let looked_up = name.clone();
    let upstream = tokio::task::spawn_blocking(move || {
        botbook_drivers::desktop_containers::proxy_address(&looked_up)
    })
    .await
    .map_err(|_| Error::Storage)?
    .map(|address| match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    });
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
            upstream,
        },
    )?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]))
}

/// The gateway shows this answer to the visitor, so the reason says which step failed. It never
/// carries the cookie or the session.
fn refuse(name: &str, error: Error, reason: &'static str) -> Response {
    let desktop: String = name.chars().take(80).collect();
    log::emit(
        Level::Warn,
        "desktop_refused",
        json!({"desktop": desktop, "reason": reason}),
    );
    let (status, code) = match error {
        Error::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
        // Not 502: a proxy such as Cloudflare replaces that body with its own page.
        _ => (StatusCode::SERVICE_UNAVAILABLE, "driver_unavailable"),
    };
    (status, Json(json!({"error": code, "reason": reason}))).into_response()
}

/// Asked by the gateway for every desktop request and socket.
pub(super) async fn check(
    State(state): State<ApiState>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let found = {
        let all = tickets().lock().map_err(|_| Error::Storage)?;
        cookie_value(&headers).find_map(|value| {
            all.get(value)
                .filter(|t| t.desktop == name && t.expires > Instant::now())
                .map(|t| {
                    let session = Secret::new(t.session.expose().to_owned());
                    (t.org, session, t.upstream.clone())
                })
        })
    };
    let Some((org, session, upstream)) = found else {
        let reason = match cookie_value(&headers).next() {
            None => "no_cookie",
            Some(_) => "unknown_ticket",
        };
        return Ok(refuse(&name, Error::Unauthorized, reason));
    };
    let sign_in =
        botbook_drivers::desktop_containers::authorization(&state.store.desktop_password(&name)?);
    match db(state.store, org, session, |_, actor| actor.admin()).await {
        Ok(()) => Ok(match upstream {
            Some(upstream) => (
                StatusCode::NO_CONTENT,
                [
                    (UPSTREAM, upstream),
                    (UPSTREAM_SIGN_IN, sign_in.expose().to_owned()),
                ],
            )
                .into_response(),
            None => refuse(&name, Error::DriverUnavailable, "no_desktop_service"),
        }),
        Err(ApiError(Error::Unauthorized | Error::Forbidden)) => {
            Ok(refuse(&name, Error::Unauthorized, "session_refused"))
        }
        Err(error) => Err(error),
    }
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

    async fn refused(response: axum::response::Response, reason: &str) {
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["reason"], reason);
    }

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
        let app = crate::router(store.clone());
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
        // No cluster here, so there is no address to forward to.
        let unplaced = check(&name, Some(cookie)).await.unwrap();
        assert_eq!(unplaced.status(), StatusCode::SERVICE_UNAVAILABLE);
        super::tickets()
            .lock()
            .unwrap()
            .get_mut(cookie.split_once('=').unwrap().1)
            .unwrap()
            .upstream = Some("10.43.7.9".into());
        let accepted = check(&name, Some(cookie)).await.unwrap();
        assert_eq!(accepted.status(), StatusCode::NO_CONTENT);
        assert_eq!(accepted.headers()[super::UPSTREAM], "10.43.7.9");
        assert_eq!(
            accepted.headers()[super::UPSTREAM_SIGN_IN],
            botbook_drivers::desktop_containers::authorization(
                &store.desktop_password(&name).unwrap()
            )
            .expose()
        );
        for (name, cookie, reason) in [
            (name.as_str(), None, "no_cookie"),
            (
                name.as_str(),
                Some("botbook_desktop=guess"),
                "unknown_ticket",
            ),
            ("botbook-desktop-other", Some(cookie), "unknown_ticket"),
        ] {
            refused(check(name, cookie).await.unwrap(), reason).await;
        }
        let second = ticket(&name, token.expose()).await.unwrap();
        let second = second.headers()["set-cookie"].to_str().unwrap();
        let second = second.split(';').next().unwrap().to_owned();
        // Removing a desktop ends its tickets, even when the cluster then refuses the removal.
        let remove = Request::post(format!("/v1/orgs/{org}/desktop-containers/{name}/remove"))
            .header("authorization", format!("Bearer {}", token.expose()));
        app.clone()
            .oneshot(remove.body(Body::empty()).unwrap())
            .await
            .unwrap();
        for old in [cookie, second.as_str()] {
            refused(check(&name, Some(old)).await.unwrap(), "unknown_ticket").await;
        }
        let renewed = ticket(&name, token.expose()).await.unwrap();
        let renewed = renewed.headers()["set-cookie"].to_str().unwrap();
        let cookie = renewed.split(';').next().unwrap();
        db.revoke_token(&owner, owner.token_id).unwrap();
        refused(check(&name, Some(cookie)).await.unwrap(), "session_refused").await;
    }
}
