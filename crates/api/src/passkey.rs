use super::{ApiError, ApiState, bearer, db, identity::TokenResponse};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use botbook_core::{Error, Secret, Uuid};
use botbook_store::ui_documents::UiDocument;
use ring::{
    digest::{SHA256, digest},
    rand::{SecureRandom, SystemRandom},
    signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use utoipa::ToSchema;

const P256_SPKI_HEADER: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];
const CHALLENGE_TTL_SECS: i64 = 300;
const MAX_CHALLENGES: usize = 512;

#[derive(Clone)]
struct PendingChallenge {
    org_id: Uuid,
    user_id: Uuid,
    purpose: &'static str,
    expires_at: i64,
    origin: String,
}

fn challenges() -> &'static Mutex<HashMap<String, PendingChallenge>> {
    static STORE: OnceLock<Mutex<HashMap<String, PendingChallenge>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn b64url_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        }
    }
    out
}

fn b64url_decode(input: &str) -> Result<Vec<u8>, Error> {
    let trimmed = input.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity((trimmed.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for byte in trimmed.bytes() {
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return Err(Error::InvalidInput),
        } as u32;
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn extract_p256_uncompressed(spki: &[u8]) -> Result<Vec<u8>, Error> {
    if spki.len() == 65 && spki[0] == 0x04 {
        return Ok(spki.to_vec());
    }
    if spki.len() == 91 && spki[..26] == P256_SPKI_HEADER && spki[26] == 0x04 {
        return Ok(spki[26..].to_vec());
    }
    Err(Error::InvalidInput)
}

fn issue_challenge(
    org_id: Uuid,
    user_id: Uuid,
    purpose: &'static str,
    origin: &str,
) -> Result<String, Error> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::Storage)?;
    let challenge = b64url_encode(&bytes);
    let now = now_unix();
    let mut guard = challenges().lock().map_err(|_| Error::Storage)?;
    // One pending challenge per (org, user, purpose): a repeated begin replaces the earlier one,
    // so unauthenticated callers cannot fill the table for everybody else.
    guard.retain(|_, v| {
        v.expires_at > now && !(v.org_id == org_id && v.user_id == user_id && v.purpose == purpose)
    });
    if guard.len() >= MAX_CHALLENGES {
        return Err(Error::RateLimited);
    }
    guard.insert(
        challenge.clone(),
        PendingChallenge {
            org_id,
            user_id,
            purpose,
            expires_at: now + CHALLENGE_TTL_SECS,
            origin: origin.to_owned(),
        },
    );
    Ok(challenge)
}

fn consume_challenge(
    challenge: &str,
    org_id: Uuid,
    user_id: Uuid,
    purpose: &'static str,
    origin: &str,
) -> Result<(), Error> {
    let now = now_unix();
    let mut guard = challenges().lock().map_err(|_| Error::Storage)?;
    let entry = guard.remove(challenge).ok_or(Error::Unauthorized)?;
    if entry.expires_at <= now
        || entry.org_id != org_id
        || entry.user_id != user_id
        || entry.purpose != purpose
        || entry.origin != origin
    {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredPasskey {
    id: String,
    user_id: Uuid,
    label: String,
    public_key_b64: String,
    created_at: i64,
    #[serde(default)]
    origin: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PasskeyView {
    pub id: String,
    pub label: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PasskeyRegisterBeginResponse {
    pub challenge: String,
    pub user_id: String,
    pub user_name: String,
    pub existing_credential_ids: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyRegisterFinishRequest {
    pub label: String,
    pub credential_id: String,
    pub public_key_spki_b64: String,
    pub client_data_json_b64: String,
    /// Adding a sign-in factor needs the password again, not just a token.
    #[schema(value_type=String,format=Password,write_only)]
    pub password: Secret,
    /// Authenticator or recovery code; required while TOTP is on.
    #[serde(default)]
    #[schema(value_type=Option<String>,write_only)]
    pub code: Option<Secret>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyAuthBeginRequest {
    pub username: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PasskeyAuthBeginResponse {
    pub challenge: String,
    pub allow_credential_ids: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyAuthFinishRequest {
    pub username: String,
    /// Required on a device that is not trusted yet.
    #[serde(default)]
    #[schema(value_type=Option<String>,format=Password,write_only)]
    pub password: Option<Secret>,
    /// Secret from an earlier password and passkey sign-in on this browser.
    #[serde(default)]
    #[schema(value_type=Option<String>,write_only)]
    pub device: Option<Secret>,
    pub credential_id: String,
    pub authenticator_data_b64: String,
    pub client_data_json_b64: String,
    pub signature_b64: String,
}

#[derive(Deserialize)]
struct ClientDataJson {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
    #[serde(default, rename = "crossOrigin")]
    cross_origin: bool,
    #[serde(default, rename = "topOrigin")]
    top_origin: Option<String>,
}

fn canonical_origin(raw: &str) -> Result<url::Url, Error> {
    let url = url::Url::parse(raw).map_err(|_| Error::Unauthorized)?;
    if url.origin().ascii_serialization() != raw
        || !(url.scheme() == "https"
            || (url.scheme() == "http"
                && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))))
    {
        return Err(Error::Unauthorized);
    }
    Ok(url)
}

/// The origin of the request's own Host authority (http only for loopback).
fn direct_origin(host: &str) -> Result<String, Error> {
    let host_url = url::Url::parse(&format!("https://{host}")).map_err(|_| Error::Unauthorized)?;
    let scheme = if matches!(
        host_url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    ) {
        "http"
    } else {
        "https"
    };
    let origin = format!("{scheme}://{host}");
    canonical_origin(&origin)?;
    Ok(origin)
}

/// Trust explicit browser origins or the direct request authority; never forwarded headers.
fn expected_origin_with_config(headers: &HeaderMap, configured: &str) -> Result<String, Error> {
    let request_origin = headers
        .get("origin")
        .map(|value| value.to_str().map_err(|_| Error::Unauthorized))
        .transpose()?;
    let host = headers
        .get("host")
        .map(|value| value.to_str().map_err(|_| Error::Unauthorized))
        .transpose()?;
    let origin = if let Some(origin) = request_origin {
        canonical_origin(origin)?;
        origin.to_owned()
    } else {
        direct_origin(host.ok_or(Error::Unauthorized)?)?
    };
    let origins: Vec<&str> = configured
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    if !origins.is_empty() {
        if origins.len() > 32 {
            return Err(Error::Unauthorized);
        }
        for value in &origins {
            canonical_origin(value)?;
        }
        // The built-in UI is same-origin, so its own host must pass even when it is not listed.
        let direct = host.and_then(|host| direct_origin(host).ok());
        if !origins.contains(&origin.as_str()) && direct.as_deref() != Some(origin.as_str()) {
            return Err(Error::Unauthorized);
        }
    } else {
        let parsed = canonical_origin(&origin)?;
        let host = host.ok_or(Error::Unauthorized)?;
        let expected = format!("{}://{host}", parsed.scheme());
        if canonical_origin(&expected)?.origin() != parsed.origin() {
            return Err(Error::Unauthorized);
        }
    }
    Ok(origin)
}

fn expected_origin(headers: &HeaderMap) -> Result<String, Error> {
    let configured = match std::env::var("UI_ORIGINS") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => String::new(),
        Err(_) => return Err(Error::Unauthorized),
    };
    expected_origin_with_config(headers, &configured)
}

fn validate_authenticator_data(data: &[u8], rp_id: &str) -> Result<(), Error> {
    if data.len() < 37 || (data[32] & 0x05) != 0x05 {
        return Err(Error::Unauthorized);
    }
    let expected = digest(&SHA256, rp_id.as_bytes());
    if data[..32] != *expected.as_ref() {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

fn verify_assertion(
    public_key: &[u8],
    auth_data: &[u8],
    client_data: &[u8],
    signature: &[u8],
) -> Result<(), Error> {
    let client_hash = digest(&SHA256, client_data);
    let mut signed = Vec::with_capacity(auth_data.len() + 32);
    signed.extend_from_slice(auth_data);
    signed.extend_from_slice(client_hash.as_ref());
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public_key)
        .verify(&signed, signature)
        .map_err(|_| Error::Unauthorized)
}

fn primary_org_from_root(root: &std::path::Path) -> Result<Uuid, Error> {
    let bytes = std::fs::read(root.join("organization.json")).map_err(|_| Error::Unauthorized)?;
    serde_json::from_slice(&bytes).map_err(|_| Error::Unauthorized)
}

#[utoipa::path(get,path="/v1/orgs/{org}/auth/passkeys",params(("org"=Uuid,Path)),responses((status=200,body=Vec<PasskeyView>),(status=401)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<PasskeyView>>, ApiError> {
    let items = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.ui_document::<Vec<StoredPasskey>>(&actor, UiDocument::UserPasskeys(actor.user_id))
    })
    .await?;
    Ok(Json(
        items
            .into_iter()
            .map(|k| PasskeyView {
                id: k.id,
                label: k.label,
                created_at: k.created_at,
            })
            .collect(),
    ))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/auth/passkeys/{id}",params(("org"=Uuid,Path),("id"=String,Path)),responses((status=204),(status=401),(status=404)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(
            &actor,
            UiDocument::UserPasskeys(actor.user_id),
            |items: &mut Vec<StoredPasskey>| {
                let before = items.len();
                items.retain(|k| k.id != id);
                if items.len() == before {
                    return Err(Error::NotFound);
                }
                Ok(())
            },
        )
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post,path="/v1/orgs/{org}/auth/passkeys/register/begin",params(("org"=Uuid,Path)),responses((status=200,body=PasskeyRegisterBeginResponse),(status=401)),security(("bearer"=[])))]
pub(super) async fn register_begin(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<PasskeyRegisterBeginResponse>, ApiError> {
    let origin = expected_origin(&headers)?;
    let (user_id, user_name, existing) =
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            actor.write()?;
            let existing = db.ui_document::<Vec<StoredPasskey>>(
                &actor,
                UiDocument::UserPasskeys(actor.user_id),
            )?;
            let name = db
                .list_users(&actor)
                .ok()
                .and_then(|list| {
                    list.into_iter()
                        .find(|u| u.id == actor.user_id)
                        .map(|u| u.username)
                })
                .unwrap_or_else(|| actor.user_id.to_string());
            Ok((actor.user_id, name, existing))
        })
        .await?;
    let challenge = issue_challenge(org, user_id, "register", &origin)?;
    Ok(Json(PasskeyRegisterBeginResponse {
        challenge,
        user_id: b64url_encode(user_id.as_bytes()),
        user_name,
        existing_credential_ids: existing
            .into_iter()
            .filter(|k| k.user_id == user_id)
            .map(|k| k.id)
            .collect(),
    }))
}

#[utoipa::path(post,path="/v1/orgs/{org}/auth/passkeys/register/finish",params(("org"=Uuid,Path)),request_body=PasskeyRegisterFinishRequest,responses((status=201,body=PasskeyView),(status=400),(status=401)),security(("bearer"=[])))]
pub(super) async fn register_finish(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<PasskeyRegisterFinishRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<PasskeyView>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let label = body.label.trim().to_owned();
    if label.is_empty()
        || label.len() > 80
        || body.credential_id.is_empty()
        || body.credential_id.len() > 512
    {
        return Err(Error::InvalidInput.into());
    }
    let origin = expected_origin(&headers)?;
    let client_bytes = b64url_decode(&body.client_data_json_b64)?;
    let client_data: ClientDataJson =
        serde_json::from_slice(&client_bytes).map_err(|_| Error::InvalidInput)?;
    if client_data.kind != "webauthn.create"
        || client_data.origin != origin
        || client_data.cross_origin
        || client_data.top_origin.is_some()
    {
        return Err(Error::Unauthorized.into());
    }
    let spki = b64url_decode(&body.public_key_spki_b64)?;
    let pubkey_65 = extract_p256_uncompressed(&spki)?;
    let permit = state
        .login_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    let view = db(state.store, org, bearer(&headers)?, move |db, actor| {
        let _permit = permit;
        actor.write()?;
        db.reauthenticate_with_factor(&actor, &body.password, body.code.as_ref())?;
        db.update_ui_document(
            &actor,
            UiDocument::UserPasskeys(actor.user_id),
            |items: &mut Vec<StoredPasskey>| {
                consume_challenge(
                    &client_data.challenge,
                    org,
                    actor.user_id,
                    "register",
                    &origin,
                )?;
                if items.len() >= 32 || items.iter().any(|key| key.id == body.credential_id) {
                    return Err(Error::Conflict);
                }
                let created = StoredPasskey {
                    id: body.credential_id,
                    user_id: actor.user_id,
                    label,
                    public_key_b64: b64url_encode(&pubkey_65),
                    created_at: now_unix(),
                    origin,
                };
                let view = PasskeyView {
                    id: created.id.clone(),
                    label: created.label.clone(),
                    created_at: created.created_at,
                };
                items.push(created);
                Ok(view)
            },
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(view)))
}

#[utoipa::path(post,path="/v1/auth/passkey/begin",request_body=PasskeyAuthBeginRequest,responses((status=200,body=PasskeyAuthBeginResponse),(status=401)))]
pub(super) async fn auth_begin(
    State(state): State<ApiState>,
    headers: HeaderMap,
    body: Result<Json<PasskeyAuthBeginRequest>, JsonRejection>,
) -> Result<Json<PasskeyAuthBeginResponse>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let origin = expected_origin(&headers)?;
    let expected = origin.clone();
    let username = body.username.trim().to_owned();
    if username.is_empty() || username.len() > 200 {
        return Err(Error::InvalidInput.into());
    }
    let store = state.store.clone();
    let root = store.root().to_path_buf();
    let (org, user_id, allow_credential_ids) =
        tokio::task::spawn_blocking(move || -> Result<(Uuid, Uuid, Vec<String>), Error> {
            let org = primary_org_from_root(&root)?;
            let db = store.open(org)?;
            let user_id = db
                .user_id_for_username(&username)?
                .ok_or(Error::Unauthorized)?;
            let keys: Vec<StoredPasskey> = db.worker_user_passkeys(user_id)?;
            let ids: Vec<String> = keys
                .into_iter()
                .filter(|k| k.user_id == user_id && k.origin == expected)
                .map(|k| k.id)
                .collect();
            if ids.is_empty() {
                return Err(Error::Unauthorized);
            }
            Ok((org, user_id, ids))
        })
        .await
        .map_err(|_| Error::Storage)??;
    let challenge = issue_challenge(org, user_id, "auth", &origin)?;
    Ok(Json(PasskeyAuthBeginResponse {
        challenge,
        allow_credential_ids,
    }))
}

#[utoipa::path(post,path="/v1/auth/passkey/finish",request_body=PasskeyAuthFinishRequest,responses((status=200,body=TokenResponse),(status=401),(status=429)))]
pub(super) async fn auth_finish(
    State(state): State<ApiState>,
    headers: HeaderMap,
    body: Result<Json<PasskeyAuthFinishRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let origin = expected_origin(&headers)?;
    let permit = state
        .login_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    // Held by the closure so shutdown waits for the session and trusted-device writes.
    let reservation = state.store.api_operation()?;
    let store = state.store.clone();
    let root = store.root().to_path_buf();
    let (org, grant, device) = tokio::task::spawn_blocking(
        move || -> Result<(Uuid, botbook_core::TokenGrant, Option<Secret>), Error> {
            let _permit = permit;
            let _reservation = reservation;
            let org = primary_org_from_root(&root)?;
            let mut db = store.open(org)?;
            let user_id = db
                .user_id_for_username(body.username.trim())?
                .ok_or(Error::Unauthorized)?;
            let client_bytes = b64url_decode(&body.client_data_json_b64)?;
            let client_data: ClientDataJson =
                serde_json::from_slice(&client_bytes).map_err(|_| Error::Unauthorized)?;
            if client_data.kind != "webauthn.get"
                || client_data.origin != origin
                || client_data.cross_origin
                || client_data.top_origin.is_some()
            {
                return Err(Error::Unauthorized);
            }
            consume_challenge(&client_data.challenge, org, user_id, "auth", &origin)?;
            let origin_url = canonical_origin(&origin)?;
            let rp_host = origin_url.host_str().ok_or(Error::Unauthorized)?;
            let auth_data = b64url_decode(&body.authenticator_data_b64)?;
            validate_authenticator_data(&auth_data, rp_host)?;
            let keys: Vec<StoredPasskey> = db.worker_user_passkeys(user_id)?;
            let stored = keys
                .into_iter()
                .find(|k| k.user_id == user_id && k.id == body.credential_id && k.origin == origin)
                .ok_or(Error::Unauthorized)?;
            let pubkey_bytes = b64url_decode(&stored.public_key_b64)?;
            let sig_bytes = b64url_decode(&body.signature_b64)?;
            verify_assertion(&pubkey_bytes, &auth_data, &client_bytes, &sig_bytes)?;
            let username = body.username.trim();
            let password = body.password.as_ref().filter(|p| !p.expose().is_empty());
            let (grant, device) = match (password, &body.device) {
                (Some(password), _) => {
                    let grant = db.login_with_verified_passkey(
                        username,
                        password,
                        &stored.id,
                        &origin,
                        &stored.public_key_b64,
                    )?;
                    let device = db.trust_device(grant.info.user_id)?;
                    (grant, Some(device))
                }
                (None, Some(device)) => (
                    db.login_with_trusted_passkey(
                        username,
                        device,
                        &stored.id,
                        &origin,
                        &stored.public_key_b64,
                    )?,
                    None,
                ),
                (None, None) => return Err(Error::Unauthorized),
            };
            Ok((org, grant, device))
        },
    )
    .await
    .map_err(|_| Error::Storage)??;

    let mut response = (
        StatusCode::OK,
        [("cache-control", "no-store")],
        Json(TokenResponse {
            token: grant.token.expose().to_owned(),
            info: grant.info,
        }),
    )
        .into_response();
    response.headers_mut().insert(
        HeaderName::from_static("x-organization-id"),
        HeaderValue::from_str(&org.to_string()).map_err(|_| Error::Storage)?,
    );
    // Shown once; the browser keeps it to sign in with the passkey alone next time.
    if let Some(device) = device {
        response.headers_mut().insert(
            HeaderName::from_static("x-trusted-device"),
            HeaderValue::from_str(device.expose()).map_err(|_| Error::Storage)?,
        );
    }
    Ok(response)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/auth/passkeys", get(list))
        .route("/v1/orgs/{org}/auth/passkeys/{id}", delete(remove))
        .route(
            "/v1/orgs/{org}/auth/passkeys/register/begin",
            post(register_begin),
        )
        .route(
            "/v1/orgs/{org}/auth/passkeys/register/finish",
            post(register_finish),
        )
        .route("/v1/auth/passkey/begin", post(auth_begin))
        .route("/v1/auth/passkey/finish", post(auth_finish))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use botbook_store::Store;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
    use serde_json::json;
    use tower::ServiceExt;

    #[test]
    fn repeated_challenge_requests_for_one_user_keep_a_single_pending_entry() {
        let (org, user) = (Uuid::new_v4(), Uuid::new_v4());
        for _ in 0..(MAX_CHALLENGES * 2) {
            issue_challenge(org, user, "auth", "https://botbook.local").unwrap();
        }
        let held = challenges()
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.user_id == user)
            .count();
        assert_eq!(held, 1);
    }

    #[test]
    fn assertions_require_user_verification_and_the_expected_rp() {
        let mut data = digest(&SHA256, b"botbook.local").as_ref().to_vec();
        data.extend_from_slice(&[0x01, 0, 0, 0, 1]);
        assert!(validate_authenticator_data(&data, "botbook.local").is_err());
        data[32] = 0x05;
        assert!(validate_authenticator_data(&data, "botbook.local").is_ok());
        assert!(validate_authenticator_data(&data, "attacker.local").is_err());
        assert!(validate_authenticator_data(&data[..36], "botbook.local").is_err());
    }

    #[test]
    fn passkey_origins_require_direct_authority_or_explicit_configuration() {
        let mut headers = HeaderMap::new();
        headers.insert("host", HeaderValue::from_static("botbook.local"));
        assert_eq!(
            expected_origin_with_config(&headers, "").unwrap(),
            "https://botbook.local"
        );
        headers.insert("origin", HeaderValue::from_static("https://attacker.local"));
        assert!(expected_origin_with_config(&headers, "").is_err());
        headers.insert(
            "x-forwarded-host",
            HeaderValue::from_static("attacker.local"),
        );
        assert!(expected_origin_with_config(&headers, "").is_err());
        assert!(expected_origin_with_config(&headers, "https://botbook.local").is_err());
        headers.insert(
            "origin",
            HeaderValue::from_static("https://ui.botbook.local"),
        );
        assert_eq!(
            expected_origin_with_config(&headers, "https://ui.botbook.local").unwrap(),
            "https://ui.botbook.local"
        );
        // Same-origin UI requests pass even when only other origins are listed.
        headers.insert("origin", HeaderValue::from_static("https://botbook.local"));
        assert_eq!(
            expected_origin_with_config(&headers, "https://ui.botbook.local").unwrap(),
            "https://botbook.local"
        );
        for bad in [
            "http://botbook.local",
            "https://botbook.local/path",
            "https://user@botbook.local",
            "https://botbook.local/",
        ] {
            assert!(canonical_origin(bad).is_err());
        }
        assert!(canonical_origin("http://localhost:8000").is_ok());
    }

    #[tokio::test]
    async fn read_scope_cannot_register_or_remove_personal_passkeys() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap(
                "Factors",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let read = db
            .create_user(
                &owner,
                "readonly",
                &Secret::new("reader test password".into()),
                botbook_core::Role::Member,
                botbook_core::Scope::Read,
            )
            .unwrap();
        let before = db.verify_audit().unwrap();
        let app = crate::router(store);
        for (method, suffix, body) in [("POST", "register/begin", ""), ("DELETE", "credential", "")]
        {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(format!("/v1/orgs/{org}/auth/passkeys/{suffix}"))
                        .header("host", "botbook.local")
                        .header("authorization", format!("Bearer {}", read.expose()))
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        assert_eq!(db.verify_audit().unwrap(), before);
    }

    #[tokio::test]
    async fn passkey_es256_registration_and_2fa_login_verify_signature() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "PasskeyOrg",
                "owner",
                &Secret::new("owner password 123".into()),
            )
            .unwrap();
        std::fs::write(
            dir.path().join("organization.json"),
            serde_json::to_vec(&org).unwrap(),
        )
        .unwrap();
        let app = crate::router(store);

        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let keypair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
                .unwrap();
        let mut spki = Vec::from(P256_SPKI_HEADER);
        spki.extend_from_slice(keypair.public_key().as_ref());

        // 1. Begin registration
        let reg_begin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .header("host", "botbook.local")
                    .uri(format!("/v1/orgs/{org}/auth/passkeys/register/begin"))
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_begin.status(), StatusCode::OK);
        let reg_begin_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(reg_begin.into_body(), 65536).await.unwrap()).unwrap();
        let reg_challenge = reg_begin_json["challenge"].as_str().unwrap().to_owned();

        // 2. Finish registration
        let reg_client = serde_json::to_vec(&json!({
            "type": "webauthn.create",
            "challenge": reg_challenge,
            "origin": "https://botbook.local"
        }))
        .unwrap();
        // A token alone, or with a wrong password, cannot add a sign-in factor.
        for (password, expected) in [
            (None, StatusCode::BAD_REQUEST),
            (Some("wrong password 123"), StatusCode::UNAUTHORIZED),
            (Some("owner password 123"), StatusCode::CREATED),
        ] {
            let mut body = json!({
                "label": "MacBook Touch ID",
                "credential_id": "cred-123",
                "public_key_spki_b64": b64url_encode(&spki),
                "client_data_json_b64": b64url_encode(&reg_client)
            });
            if let Some(password) = password {
                body["password"] = json!(password);
            }
            let reg_finish = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .header("host", "botbook.local")
                        .uri(format!("/v1/orgs/{org}/auth/passkeys/register/finish"))
                        .header("authorization", format!("Bearer {}", token.expose()))
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(reg_finish.status(), expected);
        }

        // The password alone no longer signs this account in, and the answer says what is missing.
        let password_only = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"username": "owner", "password": "owner password 123"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(password_only.status(), StatusCode::UNAUTHORIZED);
        let refusal: serde_json::Value =
            serde_json::from_slice(&to_bytes(password_only.into_body(), 4096).await.unwrap())
                .unwrap();
        assert_eq!(refusal["error"], "second_factor_required");

        // 3. Begin 2FA passkey login
        let auth_begin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .header("host", "botbook.local")
                    .uri("/v1/auth/passkey/begin")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"username": "owner"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auth_begin.status(), StatusCode::OK);
        let auth_begin_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(auth_begin.into_body(), 65536).await.unwrap())
                .unwrap();
        let auth_challenge = auth_begin_json["challenge"].as_str().unwrap().to_owned();

        // 4. Sign assertion with ECDSA P-256 keypair
        let auth_client = serde_json::to_vec(&json!({
            "type": "webauthn.get",
            "challenge": auth_challenge,
            "origin": "https://botbook.local"
        }))
        .unwrap();
        let mut auth_data = Vec::with_capacity(37);
        auth_data.extend_from_slice(digest(&SHA256, b"botbook.local").as_ref());
        auth_data.push(0x05); // UP | UV
        auth_data.extend_from_slice(&1u32.to_be_bytes());
        let mut signed = auth_data.clone();
        signed.extend_from_slice(digest(&SHA256, &auth_client).as_ref());
        let sig = keypair.sign(&rng, &signed).unwrap();
        let mut invalid_signature = sig.as_ref().to_vec();
        let last = invalid_signature.len() - 1;
        invalid_signature[last] ^= 1;
        assert!(
            verify_assertion(
                keypair.public_key().as_ref(),
                &auth_data,
                &auth_client,
                &invalid_signature
            )
            .is_err()
        );
        assert!(
            verify_assertion(
                keypair.public_key().as_ref(),
                &auth_data,
                &auth_client,
                sig.as_ref()
            )
            .is_ok()
        );

        let auth_finish = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .header("host", "botbook.local")
                    .uri("/v1/auth/passkey/finish")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "username": "owner",
                            "password": "owner password 123",
                            "credential_id": "cred-123",
                            "authenticator_data_b64": b64url_encode(&auth_data),
                            "client_data_json_b64": b64url_encode(&auth_client),
                            "signature_b64": b64url_encode(sig.as_ref())
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auth_finish.status(), StatusCode::OK);
        assert_eq!(
            auth_finish.headers().get("x-organization-id").unwrap(),
            &org.to_string()
        );
        let device = auth_finish
            .headers()
            .get("x-trusted-device")
            .expect("a full sign-in trusts the device")
            .to_str()
            .unwrap()
            .to_owned();

        // 5. The passkey alone is enough on that device, and only on that device.
        let alone = |extra: serde_json::Value| passkey_login(&app, &keypair, &rng, extra);
        let (status, header) = alone(json!({"device": device})).await;
        assert_eq!(status, StatusCode::OK);
        assert!(header.is_none(), "a trusted device is not issued twice");
        assert_eq!(alone(json!({})).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(
            alone(json!({"device": "bb_not_a_known_device"})).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            alone(json!({"password": "wrong password 123", "device": device}))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    /// One passkey sign-in with extra body fields; returns the status and any new device secret.
    async fn passkey_login(
        app: &axum::Router,
        keypair: &EcdsaKeyPair,
        rng: &SystemRandom,
        extra: serde_json::Value,
    ) -> (StatusCode, Option<String>) {
        let begin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .header("host", "botbook.local")
                    .uri("/v1/auth/passkey/begin")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"username": "owner"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let begin: serde_json::Value =
            serde_json::from_slice(&to_bytes(begin.into_body(), 65536).await.unwrap()).unwrap();
        let client = serde_json::to_vec(&json!({
            "type": "webauthn.get",
            "challenge": begin["challenge"],
            "origin": "https://botbook.local"
        }))
        .unwrap();
        let mut data = Vec::with_capacity(37);
        data.extend_from_slice(digest(&SHA256, b"botbook.local").as_ref());
        data.push(0x05);
        data.extend_from_slice(&1u32.to_be_bytes());
        let mut signed = data.clone();
        signed.extend_from_slice(digest(&SHA256, &client).as_ref());
        let signature = keypair.sign(rng, &signed).unwrap();
        let mut body = json!({
            "username": "owner",
            "credential_id": "cred-123",
            "authenticator_data_b64": b64url_encode(&data),
            "client_data_json_b64": b64url_encode(&client),
            "signature_b64": b64url_encode(signature.as_ref())
        });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .header("host", "botbook.local")
                    .uri("/v1/auth/passkey/finish")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let device = response
            .headers()
            .get("x-trusted-device")
            .map(|v| v.to_str().unwrap().to_owned());
        (response.status(), device)
    }
}
