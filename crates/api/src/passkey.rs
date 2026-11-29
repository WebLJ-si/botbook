use super::{ApiError, ApiState, bearer, db, identity::TokenResponse};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use botbook_core::{Error, Secret, Uuid};
use ring::{
    digest::{SHA256, digest},
    rand::{SecureRandom, SystemRandom},
    signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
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

fn issue_challenge(org_id: Uuid, user_id: Uuid, purpose: &'static str) -> Result<String, Error> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::Storage)?;
    let challenge = b64url_encode(&bytes);
    let now = now_unix();
    let mut guard = challenges().lock().map_err(|_| Error::Storage)?;
    guard.retain(|_, v| v.expires_at > now);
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
        },
    );
    Ok(challenge)
}

fn consume_challenge(
    challenge: &str,
    org_id: Uuid,
    user_id: Uuid,
    purpose: &'static str,
) -> Result<(), Error> {
    let now = now_unix();
    let mut guard = challenges().lock().map_err(|_| Error::Storage)?;
    let entry = guard.remove(challenge).ok_or(Error::Unauthorized)?;
    if entry.expires_at <= now
        || entry.org_id != org_id
        || entry.user_id != user_id
        || entry.purpose != purpose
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
    #[schema(value_type=String,format=Password,write_only)]
    pub password: Secret,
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
}

fn passkey_file(root: &std::path::Path, org: Uuid) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join("passkeys.json")
}

fn load_passkeys(root: &std::path::Path, org: Uuid) -> Result<Vec<StoredPasskey>, Error> {
    let path = passkey_file(root, org);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(Error::Storage),
    }
}

fn save_passkeys(root: &std::path::Path, org: Uuid, items: &[StoredPasskey]) -> Result<(), Error> {
    let path = passkey_file(root, org);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| Error::Storage)?;
    }
    let bytes = serde_json::to_vec_pretty(items).map_err(|_| Error::Storage)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| Error::Storage)?;
    std::fs::rename(&tmp, &path).map_err(|_| Error::Storage)?;
    Ok(())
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
    let root = state.store.root().to_path_buf();
    let user_id = db(state.store, org, bearer(&headers)?, move |_, actor| {
        Ok(actor.user_id)
    })
    .await?;
    let items = tokio::task::spawn_blocking(move || load_passkeys(&root, org))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(Json(
        items
            .into_iter()
            .filter(|k| k.user_id == user_id)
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
    let root = state.store.root().to_path_buf();
    let user_id = db(state.store, org, bearer(&headers)?, move |_, actor| {
        Ok(actor.user_id)
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let mut items = load_passkeys(&root, org)?;
        let before = items.len();
        items.retain(|k| !(k.user_id == user_id && k.id == id));
        if items.len() == before {
            return Err(Error::NotFound);
        }
        save_passkeys(&root, org, &items)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post,path="/v1/orgs/{org}/auth/passkeys/register/begin",params(("org"=Uuid,Path)),responses((status=200,body=PasskeyRegisterBeginResponse),(status=401)),security(("bearer"=[])))]
pub(super) async fn register_begin(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<PasskeyRegisterBeginResponse>, ApiError> {
    let root = state.store.root().to_path_buf();
    let (user_id, user_name) = db(state.store, org, bearer(&headers)?, move |db, actor| {
        let name = db
            .list_users(&actor)
            .ok()
            .and_then(|list| {
                list.into_iter()
                    .find(|u| u.id == actor.user_id)
                    .map(|u| u.username)
            })
            .unwrap_or_else(|| actor.user_id.to_string());
        Ok((actor.user_id, name))
    })
    .await?;
    let existing = tokio::task::spawn_blocking(move || load_passkeys(&root, org))
        .await
        .map_err(|_| Error::Storage)??;
    let challenge = issue_challenge(org, user_id, "register")?;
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
    let root = state.store.root().to_path_buf();
    let user_id = db(state.store, org, bearer(&headers)?, move |_, actor| {
        Ok(actor.user_id)
    })
    .await?;
    let client_bytes = b64url_decode(&body.client_data_json_b64)?;
    let client_data: ClientDataJson =
        serde_json::from_slice(&client_bytes).map_err(|_| Error::InvalidInput)?;
    if client_data.kind != "webauthn.create" {
        return Err(Error::Unauthorized.into());
    }
    consume_challenge(&client_data.challenge, org, user_id, "register")?;
    let spki = b64url_decode(&body.public_key_spki_b64)?;
    let pubkey_65 = extract_p256_uncompressed(&spki)?;
    let created = StoredPasskey {
        id: body.credential_id.clone(),
        user_id,
        label: label.clone(),
        public_key_b64: b64url_encode(&pubkey_65),
        created_at: now_unix(),
    };
    let view = PasskeyView {
        id: created.id.clone(),
        label: created.label.clone(),
        created_at: created.created_at,
    };
    tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let mut items = load_passkeys(&root, org)?;
        if items.iter().any(|k| k.id == created.id) {
            return Err(Error::Conflict);
        }
        items.push(created);
        save_passkeys(&root, org, &items)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok((StatusCode::CREATED, Json(view)))
}

#[utoipa::path(post,path="/v1/auth/passkey/begin",request_body=PasskeyAuthBeginRequest,responses((status=200,body=PasskeyAuthBeginResponse),(status=401)))]
pub(super) async fn auth_begin(
    State(state): State<ApiState>,
    body: Result<Json<PasskeyAuthBeginRequest>, JsonRejection>,
) -> Result<Json<PasskeyAuthBeginResponse>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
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
            let keys = load_passkeys(&root, org)?;
            let ids: Vec<String> = keys
                .into_iter()
                .filter(|k| k.user_id == user_id)
                .map(|k| k.id)
                .collect();
            if ids.is_empty() {
                return Err(Error::Unauthorized);
            }
            Ok((org, user_id, ids))
        })
        .await
        .map_err(|_| Error::Storage)??;
    let challenge = issue_challenge(org, user_id, "auth")?;
    Ok(Json(PasskeyAuthBeginResponse {
        challenge,
        allow_credential_ids,
    }))
}

#[utoipa::path(post,path="/v1/auth/passkey/finish",request_body=PasskeyAuthFinishRequest,responses((status=200,body=TokenResponse),(status=401),(status=429)))]
pub(super) async fn auth_finish(
    State(state): State<ApiState>,
    body: Result<Json<PasskeyAuthFinishRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let permit = state
        .login_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    let store = state.store.clone();
    let root = store.root().to_path_buf();
    let (org, grant) =
        tokio::task::spawn_blocking(move || -> Result<(Uuid, botbook_core::TokenGrant), Error> {
            let _permit = permit;
            let org = primary_org_from_root(&root)?;
            let mut db = store.open(org)?;
            let user_id = db
                .user_id_for_username(body.username.trim())?
                .ok_or(Error::Unauthorized)?;
            let client_bytes = b64url_decode(&body.client_data_json_b64)?;
            let client_data: ClientDataJson =
                serde_json::from_slice(&client_bytes).map_err(|_| Error::Unauthorized)?;
            if client_data.kind != "webauthn.get" {
                return Err(Error::Unauthorized);
            }
            consume_challenge(&client_data.challenge, org, user_id, "auth")?;
            let origin_url =
                url::Url::parse(&client_data.origin).map_err(|_| Error::Unauthorized)?;
            let rp_host = origin_url.host_str().ok_or(Error::Unauthorized)?;
            let auth_data = b64url_decode(&body.authenticator_data_b64)?;
            if auth_data.len() < 37 || (auth_data[32] & 0x01) == 0 {
                return Err(Error::Unauthorized);
            }
            let expected_rp_hash = digest(&SHA256, rp_host.as_bytes());
            if auth_data[..32] != *expected_rp_hash.as_ref() {
                return Err(Error::Unauthorized);
            }
            let keys = load_passkeys(&root, org)?;
            let stored = keys
                .into_iter()
                .find(|k| k.user_id == user_id && k.id == body.credential_id)
                .ok_or(Error::Unauthorized)?;
            let pubkey_bytes = b64url_decode(&stored.public_key_b64)?;
            let sig_bytes = b64url_decode(&body.signature_b64)?;
            let client_hash = digest(&SHA256, &client_bytes);
            let mut signed = Vec::with_capacity(auth_data.len() + 32);
            signed.extend_from_slice(&auth_data);
            signed.extend_from_slice(client_hash.as_ref());
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &pubkey_bytes)
                .verify(&signed, &sig_bytes)
                .map_err(|_| Error::Unauthorized)?;
            let grant = db.login_with_verified_passkey(body.username.trim(), &body.password)?;
            Ok((org, grant))
        })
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
        let reg_finish = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/orgs/{org}/auth/passkeys/register/finish"))
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "label": "MacBook Touch ID",
                            "credential_id": "cred-123",
                            "public_key_spki_b64": b64url_encode(&spki),
                            "client_data_json_b64": b64url_encode(&reg_client)
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_finish.status(), StatusCode::CREATED);

        // 3. Begin 2FA passkey login
        let auth_begin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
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

        let auth_finish = app
            .oneshot(
                Request::builder()
                    .method("POST")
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
    }
}
