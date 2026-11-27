//! Default-off, bounded Discord interaction ingress. No task or store operation is performed.
use super::ApiState;
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::State,
    http::{HeaderMap, Request, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use botbook_core::Error;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde_json::Value;

pub(super) const ROUTE: &str = "/v1/discord/interactions";
const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_TIMESTAMP_SKEW_SECONDS: u64 = 300;
const MAX_TIMESTAMP_DIGITS: usize = 20;

#[derive(Clone)]
pub struct DiscordApplicationKey([u8; 32]);

impl DiscordApplicationKey {
    /// Parse the application's public key as exactly 32 bytes of hexadecimal.
    pub fn parse(value: &str) -> botbook_core::Result<Self> {
        if value.len() != 64 || !value.is_ascii() {
            return Err(Error::InvalidInput);
        }
        let mut bytes = [0u8; 32];
        for (index, output) in bytes.iter_mut().enumerate() {
            let offset = index * 2;
            let high = hex_nibble(value.as_bytes()[offset]).ok_or(Error::InvalidInput)?;
            let low = hex_nibble(value.as_bytes()[offset + 1]).ok_or(Error::InvalidInput)?;
            *output = (high << 4) | low;
        }
        Ok(Self(bytes))
    }
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn one_ascii_header<'a>(headers: &'a HeaderMap, name: &'static str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    value.to_str().ok()
}

fn parse_timestamp(timestamp: &str) -> Option<u64> {
    if timestamp.is_empty()
        || timestamp.len() > MAX_TIMESTAMP_DIGITS
        || !timestamp.bytes().all(|byte| byte.is_ascii_digit())
        || (timestamp.len() > 1 && timestamp.starts_with('0'))
    {
        return None;
    }
    timestamp.parse().ok()
}

fn validate_declared_body_size(headers: &HeaderMap) -> Result<(), StatusCode> {
    let mut values = headers.get_all(header::CONTENT_LENGTH).iter();
    let Some(value) = values.next() else {
        return Ok(());
    };
    if values.next().is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let value = value.to_str().map_err(|_| StatusCode::BAD_REQUEST)?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let size = value
        .parse::<usize>()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if size > MAX_BODY_BYTES {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    Ok(())
}

fn decode_hex<const N: usize>(value: &str) -> Option<[u8; N]> {
    if value.len() != N * 2 || !value.is_ascii() {
        return None;
    }
    let mut decoded = [0u8; N];
    for (index, output) in decoded.iter_mut().enumerate() {
        let offset = index * 2;
        *output = (hex_nibble(value.as_bytes()[offset])? << 4)
            | hex_nibble(value.as_bytes()[offset + 1])?;
    }
    Some(decoded)
}

fn verify_signature(
    key: &DiscordApplicationKey,
    timestamp: &str,
    signature: &[u8; 64],
    body: &[u8],
) -> bool {
    let mut signed_message = Vec::with_capacity(timestamp.len() + body.len());
    signed_message.extend_from_slice(timestamp.as_bytes());
    signed_message.extend_from_slice(body);
    UnparsedPublicKey::new(&ED25519, key.0)
        .verify(&signed_message, signature)
        .is_ok()
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route(ROUTE, post(receive))
}

async fn receive(State(state): State<ApiState>, request: Request<Body>) -> Response {
    let Some(key) = state.discord_application_key else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(timestamp) =
        one_ascii_header(request.headers(), "x-signature-timestamp").map(str::to_owned)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(signature) =
        one_ascii_header(request.headers(), "x-signature-ed25519").map(str::to_owned)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if let Err(status) = validate_declared_body_size(request.headers()) {
        return status.into_response();
    }
    let Ok(now) = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
    else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    if !parse_timestamp(&timestamp)
        .is_some_and(|signed_at| signed_at.abs_diff(now) <= MAX_TIMESTAMP_SKEW_SECONDS)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(signature) = decode_hex::<64>(&signature) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let body = match to_bytes(request.into_body(), MAX_BODY_BYTES).await {
        Ok(body) => body,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    if !verify_signature(&key, &timestamp, &signature, &body) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(value) = serde_json::from_slice::<Value>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if value.get("type").and_then(Value::as_u64) != Some(1) {
        return StatusCode::NOT_IMPLEMENTED.into_response();
    }
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        axum::Json(serde_json::json!({ "type": 1 })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router_with_services_and_discord_key;
    use axum::{body::to_bytes, http::Request};
    use botbook_core::Secret;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use std::time::{SystemTime, UNIX_EPOCH};
    use tower::ServiceExt;

    fn key_pair() -> (DiscordApplicationKey, Ed25519KeyPair) {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        let key = DiscordApplicationKey(pair.public_key().as_ref().try_into().unwrap());
        (key, pair)
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn signed_request(pair: &Ed25519KeyPair, timestamp: &str, body: &[u8]) -> Request<Body> {
        let mut signed_message = timestamp.as_bytes().to_vec();
        signed_message.extend_from_slice(body);
        let signature = pair.sign(&signed_message);
        Request::builder()
            .method("POST")
            .uri(ROUTE)
            .header("x-signature-timestamp", timestamp)
            .header("x-signature-ed25519", hex_encode(signature.as_ref()))
            .body(Body::from(body.to_vec()))
            .unwrap()
    }

    fn hex_encode(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            out.push(char::from(DIGITS[usize::from(byte >> 4)]));
            out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
        }
        out
    }

    fn app(store: botbook_store::Store, key: Option<DiscordApplicationKey>) -> Router {
        let runtime = std::sync::Arc::new(botbook_drivers::runtime::CliRuntime::disabled());
        let connections =
            std::sync::Arc::new(botbook_drivers::cli_connections::CliConnections::new());
        router_with_services_and_discord_key(store, runtime, connections, key)
    }

    async fn send(app: Router, request: Request<Body>) -> Response {
        app.oneshot(request).await.unwrap()
    }

    fn task_and_diagnostic_counts(
        store: &botbook_store::Store,
        org: botbook_core::Uuid,
        token: &Secret,
    ) -> (usize, usize) {
        let diagnostics = store.diagnostics().page(None, 100).unwrap().events.len();
        let database = store.open(org).unwrap();
        let actor = database.authenticate(token).unwrap();
        let tasks = database
            .list_tasks(&actor, None, None, 100)
            .unwrap()
            .tasks
            .len();
        (tasks, diagnostics)
    }

    #[test]
    fn application_key_parser_requires_fixed_hex_public_key() {
        assert!(DiscordApplicationKey::parse(&"ab".repeat(32)).is_ok());
        assert!(DiscordApplicationKey::parse(&"ab".repeat(31)).is_err());
        assert!(DiscordApplicationKey::parse(&format!("{}z", "ab".repeat(31))).is_err());
    }

    #[tokio::test]
    async fn valid_signed_ping_returns_pong_without_persistent_side_effects() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let (key, pair) = key_pair();
        let app = app(store.clone(), Some(key));
        let before = task_and_diagnostic_counts(&store, org, &token);
        let response = send(
            app,
            signed_request(&pair, &now().to_string(), br#"{"type":1,"version":1}"#),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let bytes = to_bytes(response.into_body(), 128).await.unwrap();
        assert_eq!(bytes.as_ref(), br#"{"type":1}"#);
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn default_disabled_route_does_not_read_body_or_touch_store() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let before = task_and_diagnostic_counts(&store, org, &token);
        let response = send(
            app(store.clone(), None),
            Request::builder()
                .uri(ROUTE)
                .method("POST")
                .body(Body::from(vec![0u8; MAX_BODY_BYTES + 1]))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn invalid_signature_and_malformed_headers_fail_before_json_parse_without_store_writes() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let (key, pair) = key_pair();
        let app = app(store.clone(), Some(key));
        let before = task_and_diagnostic_counts(&store, org, &token);
        let timestamp = now().to_string();
        let mut request = signed_request(&pair, &timestamp, b"{");
        request
            .headers_mut()
            .insert("x-signature-ed25519", "00".repeat(64).parse().unwrap());
        assert_eq!(
            send(app.clone(), request).await.status(),
            StatusCode::UNAUTHORIZED
        );

        let timestamp = now().to_string();
        let original = br#"{"type":1}"#;
        let mut signed_message = timestamp.as_bytes().to_vec();
        signed_message.extend_from_slice(original);
        let signature = hex_encode(pair.sign(&signed_message).as_ref());
        let changed_body = Request::builder()
            .method("POST")
            .uri(ROUTE)
            .header("x-signature-timestamp", timestamp.clone())
            .header("x-signature-ed25519", signature)
            .body(Body::from(br#"{"type": 1}"#.to_vec()))
            .unwrap();
        assert_eq!(
            send(app.clone(), changed_body).await.status(),
            StatusCode::UNAUTHORIZED
        );

        let request = Request::builder()
            .method("POST")
            .uri(ROUTE)
            .header("x-signature-timestamp", "not-a-timestamp")
            .header("x-signature-ed25519", "not-hex")
            .body(Body::from(b"{".to_vec()))
            .unwrap();
        assert_eq!(send(app, request).await.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn stale_or_duplicate_signature_headers_fail_without_store_writes() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let (key, pair) = key_pair();
        let app = app(store.clone(), Some(key));
        let before = task_and_diagnostic_counts(&store, org, &token);
        let stale = now()
            .saturating_sub(MAX_TIMESTAMP_SKEW_SECONDS + 1)
            .to_string();
        assert_eq!(
            send(app.clone(), signed_request(&pair, &stale, br#"{"type":1}"#),)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let future = now()
            .saturating_add(MAX_TIMESTAMP_SKEW_SECONDS + 1)
            .to_string();
        assert_eq!(
            send(
                app.clone(),
                signed_request(&pair, &future, br#"{"type":1}"#),
            )
            .await
            .status(),
            StatusCode::UNAUTHORIZED
        );
        let mut duplicate = signed_request(&pair, &now().to_string(), br#"{"type":1}"#);
        let timestamp_header = duplicate.headers()["x-signature-timestamp"].clone();
        duplicate
            .headers_mut()
            .append("x-signature-timestamp", timestamp_header);
        assert_eq!(
            send(app, duplicate).await.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn oversized_body_is_rejected_without_store_writes() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let (key, pair) = key_pair();
        let app = app(store.clone(), Some(key));
        let before = task_and_diagnostic_counts(&store, org, &token);
        let body = vec![b' '; MAX_BODY_BYTES + 1];
        let request = signed_request(&pair, &now().to_string(), &body);
        assert_eq!(
            send(app, request).await.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn oversized_declared_length_is_rejected_before_body_read() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let (key, _) = key_pair();
        let app = app(store.clone(), Some(key));
        let before = task_and_diagnostic_counts(&store, org, &token);
        let request = Request::builder()
            .method("POST")
            .uri(ROUTE)
            .header("x-signature-timestamp", now().to_string())
            .header("x-signature-ed25519", "00".repeat(64))
            .header(header::CONTENT_LENGTH, (MAX_BODY_BYTES + 1).to_string())
            .body(Body::from("unread"))
            .unwrap();
        assert_eq!(
            send(app, request).await.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn signed_non_ping_and_malformed_json_fail_without_store_writes() {
        let directory = tempfile::tempdir().unwrap();
        let store = botbook_store::Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Discord",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let (key, pair) = key_pair();
        let app = app(store.clone(), Some(key));
        let before = task_and_diagnostic_counts(&store, org, &token);
        let non_ping = signed_request(&pair, &now().to_string(), br#"{"type":2}"#);
        assert_eq!(
            send(app.clone(), non_ping).await.status(),
            StatusCode::NOT_IMPLEMENTED
        );
        let malformed = signed_request(&pair, &now().to_string(), b"{");
        assert_eq!(send(app, malformed).await.status(), StatusCode::BAD_REQUEST);
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }
}
