//! Default-off, bounded Discord interaction ingress: PING and bounded guild command candidate decoding returning 501 without persistence or dispatch.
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
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::{collections::HashSet, fmt};

pub(super) const ROUTE: &str = "/v1/discord/interactions";
const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_TIMESTAMP_SKEW_SECONDS: u64 = 300;
const MAX_TIMESTAMP_DIGITS: usize = 20;
const MAX_COMMAND_OPTIONS: usize = 25;
const MAX_INTERACTION_NAME_CHARS: usize = 32;
const MAX_OPTION_VALUE_UTF16_UNITS: usize = 6_000;

/// JSON value parser that rejects repeated object keys before fields can be selected.
struct UniqueJson(Value);

impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(UniqueJsonVisitor)
    }
}

struct UniqueJsonVisitor;

impl<'de> Visitor<'de> for UniqueJsonVisitor {
    type Value = UniqueJson;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Bool(value)))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Number(value.into())))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Number(value.into())))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        serde_json::Number::from_f64(value)
            .map(Value::Number)
            .map(UniqueJson)
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::String(value.to_owned())))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::String(value)))
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Null))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Null))
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::with_capacity(sequence.size_hint().unwrap_or(0).min(64));
        while let Some(UniqueJson(value)) = sequence.next_element()? {
            values.push(value);
        }
        Ok(UniqueJson(Value::Array(values)))
    }

    fn visit_map<A>(self, mut object: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut values = serde_json::Map::new();
        let mut keys = HashSet::new();
        while let Some(key) = object.next_key::<String>()? {
            if !keys.insert(key.clone()) {
                return Err(de::Error::custom("duplicate JSON object key"));
            }
            let UniqueJson(value) = object.next_value()?;
            values.insert(key, value);
        }
        Ok(UniqueJson(Value::Object(values)))
    }
}

fn parse_unique_json(body: &[u8]) -> serde_json::Result<Value> {
    serde_json::from_slice::<UniqueJson>(body).map(|UniqueJson(value)| value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DiscordSnowflake(String);

impl DiscordSnowflake {
    fn parse(value: &Value) -> Option<Self> {
        let value = value.as_str()?;
        if value.is_empty()
            || value.len() > 20
            || (value.len() > 1 && value.starts_with('0'))
            || !value.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let numeric = value.parse::<u64>().ok()?;
        (numeric > 0).then(|| Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DiscordCommandOption {
    name: String,
    value: String,
}

/// Bounded, untrusted data extracted from a signature-verified guild slash command.
/// It contains no Botbook principal, organization, task, or authorization decision.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DiscordCommandCandidate {
    application_id: DiscordSnowflake,
    guild_id: DiscordSnowflake,
    channel_id: DiscordSnowflake,
    interaction_id: DiscordSnowflake,
    command_id: DiscordSnowflake,
    user_id: DiscordSnowflake,
    command_name: String,
    options: Vec<DiscordCommandOption>,
}

fn object_field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key)
}

fn required_snowflake(value: &Value, key: &str) -> botbook_core::Result<DiscordSnowflake> {
    object_field(value, key)
        .and_then(DiscordSnowflake::parse)
        .ok_or(Error::InvalidInput)
}

fn valid_interaction_name(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=MAX_INTERACTION_NAME_CHARS).contains(&bytes.len())
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(*byte, b'_' | b'-')
        })
}

fn decode_command_option(value: &Value) -> botbook_core::Result<DiscordCommandOption> {
    let option_type = object_field(value, "type").and_then(Value::as_u64);
    let name = object_field(value, "name").and_then(Value::as_str);
    let text = object_field(value, "value").and_then(Value::as_str);
    if option_type != Some(3)
        || object_field(value, "options").is_some()
        || !name.is_some_and(valid_interaction_name)
        || !text.is_some_and(|text| text.encode_utf16().count() <= MAX_OPTION_VALUE_UTF16_UNITS)
    {
        return Err(Error::InvalidInput);
    }
    Ok(DiscordCommandOption {
        name: name.ok_or(Error::InvalidInput)?.to_owned(),
        value: text.ok_or(Error::InvalidInput)?.to_owned(),
    })
}

fn decode_command_candidate(value: &Value) -> botbook_core::Result<DiscordCommandCandidate> {
    if object_field(value, "type").and_then(Value::as_u64) != Some(2)
        || object_field(value, "version").and_then(Value::as_u64) != Some(1)
    {
        return Err(Error::InvalidInput);
    }
    if object_field(value, "context").is_some_and(|context| context.as_u64() != Some(0)) {
        return Err(Error::InvalidInput);
    }

    let application_id = required_snowflake(value, "application_id")?;
    let guild_id = required_snowflake(value, "guild_id")?;
    let channel_id = required_snowflake(value, "channel_id")?;
    let interaction_id = required_snowflake(value, "id")?;
    let member = object_field(value, "member").ok_or(Error::InvalidInput)?;
    let member_user = object_field(member, "user").ok_or(Error::InvalidInput)?;
    let user_id = required_snowflake(member_user, "id")?;
    let data = object_field(value, "data").ok_or(Error::InvalidInput)?;
    let command_id = required_snowflake(data, "id")?;
    if object_field(data, "type").and_then(Value::as_u64) != Some(1) {
        return Err(Error::InvalidInput);
    }
    if let Some(registration_guild) = object_field(data, "guild_id")
        && DiscordSnowflake::parse(registration_guild).as_ref() != Some(&guild_id)
    {
        return Err(Error::InvalidInput);
    }
    let command_name = object_field(data, "name")
        .and_then(Value::as_str)
        .filter(|name| valid_interaction_name(name))
        .ok_or(Error::InvalidInput)?
        .to_owned();
    let mut options = Vec::new();
    let mut option_names = HashSet::new();
    if let Some(raw_options) = object_field(data, "options") {
        let raw_options = raw_options.as_array().ok_or(Error::InvalidInput)?;
        if raw_options.len() > MAX_COMMAND_OPTIONS {
            return Err(Error::InvalidInput);
        }
        options.reserve(raw_options.len());
        for raw_option in raw_options {
            let option = decode_command_option(raw_option)?;
            if !option_names.insert(option.name.clone()) {
                return Err(Error::InvalidInput);
            }
            options.push(option);
        }
    }
    Ok(DiscordCommandCandidate {
        application_id,
        guild_id,
        channel_id,
        interaction_id,
        command_id,
        user_id,
        command_name,
        options,
    })
}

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
    let Ok(value) = parse_unique_json(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match value.get("type").and_then(Value::as_u64) {
        Some(1) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            axum::Json(serde_json::json!({ "type": 1 })),
        )
            .into_response(),
        Some(2) => {
            if decode_command_candidate(&value).is_err() {
                return StatusCode::BAD_REQUEST.into_response();
            }
            StatusCode::NOT_IMPLEMENTED.into_response()
        }
        _ => StatusCode::NOT_IMPLEMENTED.into_response(),
    }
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

    fn valid_command_body() -> Vec<u8> {
        br#"{"type":2,"version":1,"id":"1001","application_id":"2002","guild_id":"3003","channel_id":"4004","context":0,"member":{"user":{"id":"5005","username":"member"},"permissions":"0","roles":["6006"]},"data":{"id":"7007","name":"task","type":1,"options":[{"type":3,"name":"text","value":"hello"}]}}"#.to_vec()
    }

    fn valid_command_value() -> Value {
        serde_json::from_slice(&valid_command_body()).unwrap()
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
    ) -> (usize, usize, usize) {
        let diagnostics = store.diagnostics().page(None, 100).unwrap().events.len();
        let database = store.open(org).unwrap();
        let actor = database.authenticate(token).unwrap();
        let tasks = database
            .list_tasks(&actor, None, None, 100)
            .unwrap()
            .tasks
            .len();
        let audit_entries = database.verify_audit().unwrap();
        (tasks, diagnostics, audit_entries)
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
        let non_ping = signed_request(&pair, &now().to_string(), br#"{"type":3}"#);
        assert_eq!(
            send(app.clone(), non_ping).await.status(),
            StatusCode::NOT_IMPLEMENTED
        );
        let malformed = signed_request(&pair, &now().to_string(), b"{");
        assert_eq!(send(app, malformed).await.status(), StatusCode::BAD_REQUEST);
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[test]
    fn command_candidate_decoder_returns_typed_bounded_values() {
        let payload = parse_unique_json(&valid_command_body()).unwrap();
        let candidate = decode_command_candidate(&payload).unwrap();
        assert_eq!(candidate.application_id.0, "2002");
        assert_eq!(candidate.guild_id.0, "3003");
        assert_eq!(candidate.channel_id.0, "4004");
        assert_eq!(candidate.interaction_id.0, "1001");
        assert_eq!(candidate.command_id.0, "7007");
        assert_eq!(candidate.user_id.0, "5005");
        assert_eq!(candidate.command_name, "task");
        assert_eq!(
            candidate.options,
            vec![DiscordCommandOption {
                name: "text".into(),
                value: "hello".into(),
            }]
        );

        let mut boundary = valid_command_value();
        boundary["application_id"] = serde_json::json!("18446744073709551615");
        boundary.as_object_mut().unwrap().remove("context");
        boundary["data"]["options"][0]["value"] = serde_json::json!("😀".repeat(3_000));
        let boundary = decode_command_candidate(&boundary).unwrap();
        assert_eq!(boundary.application_id.0, "18446744073709551615");
        assert_eq!(boundary.options[0].value.encode_utf16().count(), 6_000);
    }

    #[tokio::test]
    async fn valid_signed_command_returns_candidate_without_persistent_side_effects() {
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
            signed_request(&pair, &now().to_string(), &valid_command_body()),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
        assert!(
            to_bytes(response.into_body(), 128)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
    }

    #[tokio::test]
    async fn signed_malformed_command_shapes_fail_without_store_writes() {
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
        let mut malformed = Vec::new();

        let mut payload = valid_command_value();
        payload.as_object_mut().unwrap().remove("member");
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["member"]["user"]
            .as_object_mut()
            .unwrap()
            .remove("id");
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["context"] = serde_json::json!(2);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["version"] = serde_json::json!(2);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["type"] = serde_json::json!(2);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["guild_id"] = serde_json::json!("8008");
        malformed.push(serde_json::to_vec(&payload).unwrap());

        for invalid_id in ["01", "0", "１２", "18446744073709551616"] {
            let mut payload = valid_command_value();
            payload["guild_id"] = serde_json::json!(invalid_id);
            malformed.push(serde_json::to_vec(&payload).unwrap());
        }
        let mut payload = valid_command_value();
        payload["application_id"] = serde_json::json!(2002);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["name"] = serde_json::json!("x".repeat(33));
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["name"] = serde_json::json!("café");
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["options"][0]["options"] = serde_json::json!([]);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["options"][0]["value"] = serde_json::json!("😀".repeat(3_001));
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["options"][0]["type"] = serde_json::json!(4);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["options"][0]["value"] = serde_json::json!(true);
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["options"] = serde_json::json!(
            (0..=MAX_COMMAND_OPTIONS)
                .map(|index| {
                    serde_json::json!({"type":3,"name":format!("opt{index}"),"value":"x"})
                })
                .collect::<Vec<_>>()
        );
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut payload = valid_command_value();
        payload["data"]["options"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "type":3,"name":"text","value":"second"
            }));
        malformed.push(serde_json::to_vec(&payload).unwrap());

        let mut deep = vec![b'['; 160];
        deep.extend_from_slice(br#"{"type":2}"#);
        deep.extend(std::iter::repeat_n(b']', 160));
        malformed.push(deep);
        malformed.push(vec![0xff]);

        for body in malformed {
            assert_eq!(
                send(
                    app.clone(),
                    signed_request(&pair, &now().to_string(), &body),
                )
                .await
                .status(),
                StatusCode::BAD_REQUEST
            );
            assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
        }
    }

    #[tokio::test]
    async fn signed_duplicate_json_keys_fail_without_store_writes() {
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
        let valid = String::from_utf8(valid_command_body()).unwrap();
        let prefix = "{\"type\":2,";
        let escaped_duplicate = format!("{prefix}\"\\u0074ype\":2,{}", &valid[prefix.len()..]);
        let nested_duplicate = valid.replace(
            "\"value\":\"hello\"",
            "\"value\":\"hello\",\"value\":\"overwritten\"",
        );
        for body in [
            escaped_duplicate.into_bytes(),
            nested_duplicate.into_bytes(),
        ] {
            assert_eq!(
                send(
                    app.clone(),
                    signed_request(&pair, &now().to_string(), &body),
                )
                .await
                .status(),
                StatusCode::BAD_REQUEST
            );
            assert_eq!(task_and_diagnostic_counts(&store, org, &token), before);
        }
    }
}
