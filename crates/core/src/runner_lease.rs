//! Pure lifecycle reducer for a future authenticated runner broker.
//!
//! This module consumes a fingerprint of already validated canonical claims.
//! It does not produce or authorize those claims, persist idempotency, or
//! launch/stop a workload. Capability verification uses only a caller-supplied
//! pinned public key; it does not install or establish that trust root.

use crate::{Error, Result, Uuid};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use std::fmt;

pub const MAX_RUNNER_LEASE_TTL_SECONDS: u64 = 600;

/// Only policy supported by the proposed F2 broker contract. A future broker
/// must map this identifier to operator-owned immutable runtime settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerPolicyId {
    BotTaskV1,
}

/// Caller-selectable resource labels are finite; numerical host limits remain
/// policy-owned and are not represented as caller-controlled request fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerResourceClass {
    Small,
    Standard,
}

/// No network-enabled mode is currently part of the request contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerNetworkPolicy {
    Disabled,
}

pub const MAX_RUNNER_START_INPUT_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_RUNNER_START_OUTPUT_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum raw JSON frame for the fixed-size start request. This is checked
/// before serde parses any bytes.
pub const MAX_RUNNER_START_REQUEST_BYTES: usize = 16 * 1024;
pub const MAX_STATIC_RUNNER_POLICIES: usize = 16;

/// Canonical immutable SHA-256 content address for inputs and images. The image
/// digest may appear only in trusted static policy, never in the request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RunnerSha256Digest(String);

impl RunnerSha256Digest {
    pub fn parse(value: &str) -> Result<Self> {
        let Some(hex) = value.strip_prefix("sha256:") else {
            return Err(Error::InvalidInput);
        };
        if hex.len() != 64
            || !hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::InvalidInput);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for RunnerSha256Digest {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(D::Error::custom)
    }
}

/// Private policy fixture shape. There is deliberately no public constructor or
/// production catalog until an independently trusted policy source is selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RunnerStaticPolicy {
    policy_id: RunnerPolicyId,
    resource_class: RunnerResourceClass,
    network_policy: RunnerNetworkPolicy,
    image_digest: RunnerSha256Digest,
}

impl RunnerStaticPolicy {
    #[cfg(test)]
    fn new(
        policy_id: RunnerPolicyId,
        resource_class: RunnerResourceClass,
        network_policy: RunnerNetworkPolicy,
        image_digest: RunnerSha256Digest,
    ) -> Self {
        Self {
            policy_id,
            resource_class,
            network_policy,
            image_digest,
        }
    }
}

/// Strict, data-only workload request. Runtime image selection is intentionally
/// absent; a future broker resolves it from independently trusted static policy.
///
/// This public type intentionally does not implement `Deserialize`: decoding
/// must go through [`RunnerStartRequest::parse_json_frame`] so the frame limit
/// is applied before Serde allocates strings or nested values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunnerStartRequest {
    pub version: u16,
    pub idempotency_key: Uuid,
    pub organization_id: Uuid,
    pub task_id: Uuid,
    pub attempt_id: Uuid,
    pub profile_id: Uuid,
    pub policy_id: RunnerPolicyId,
    pub resource_class: RunnerResourceClass,
    pub network_policy: RunnerNetworkPolicy,
    pub input_digest: RunnerSha256Digest,
    pub input_size_bytes: u64,
    pub max_output_bytes: u64,
    pub issued_at_unix_seconds: u64,
    pub expires_at_unix_seconds: u64,
}

/// Serde representation used only after the public parser has checked the
/// complete frame size. Keeping this type private prevents callers from
/// bypassing that pre-allocation bound with `serde_json::from_slice`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundedRunnerStartRequestWire {
    version: u16,
    idempotency_key: Uuid,
    organization_id: Uuid,
    task_id: Uuid,
    attempt_id: Uuid,
    profile_id: Uuid,
    policy_id: RunnerPolicyId,
    resource_class: RunnerResourceClass,
    network_policy: RunnerNetworkPolicy,
    input_digest: RunnerSha256Digest,
    input_size_bytes: u64,
    max_output_bytes: u64,
    issued_at_unix_seconds: u64,
    expires_at_unix_seconds: u64,
}

impl From<BoundedRunnerStartRequestWire> for RunnerStartRequest {
    fn from(wire: BoundedRunnerStartRequestWire) -> Self {
        Self {
            version: wire.version,
            idempotency_key: wire.idempotency_key,
            organization_id: wire.organization_id,
            task_id: wire.task_id,
            attempt_id: wire.attempt_id,
            profile_id: wire.profile_id,
            policy_id: wire.policy_id,
            resource_class: wire.resource_class,
            network_policy: wire.network_policy,
            input_digest: wire.input_digest,
            input_size_bytes: wire.input_size_bytes,
            max_output_bytes: wire.max_output_bytes,
            issued_at_unix_seconds: wire.issued_at_unix_seconds,
            expires_at_unix_seconds: wire.expires_at_unix_seconds,
        }
    }
}

/// Match to code-owned static policy only; not an authorization result, image
/// pull instruction, or evidence of enforcement. It cannot be deserialized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerPolicyBinding {
    pub policy_id: RunnerPolicyId,
    pub resource_class: RunnerResourceClass,
    pub network_policy: RunnerNetworkPolicy,
    pub image_digest: RunnerSha256Digest,
    pub input_digest: RunnerSha256Digest,
    pub input_size_bytes: u64,
    pub max_output_bytes: u64,
}

/// A request whose stable claim shape and declared input digest/size were
/// checked against one supplied byte slice. It does not retain those bytes or
/// prove a later runtime consumes the same slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRunnerStartRequest {
    request: RunnerStartRequest,
}

impl ValidatedRunnerStartRequest {
    /// Resolve only against a core-owned immutable policy catalog. No approved
    /// production image is provisioned yet, so this currently fails closed.
    pub fn resolve_static_policy(&self, now_unix_seconds: u64) -> Result<RunnerPolicyBinding> {
        resolve_request_with_static_policies(
            &self.request,
            trusted_static_policy_catalog(),
            now_unix_seconds,
        )
    }
}

impl RunnerStartRequest {
    /// Parse a bounded JSON request frame. Oversized input is rejected before
    /// JSON deserialization; parser errors and invalid stable claim shapes are
    /// reduced to a non-content error.
    pub fn parse_json_frame(frame: &[u8]) -> Result<Self> {
        parse_bounded_runner_start_frame_with(frame, |bounded| {
            serde_json::from_slice::<BoundedRunnerStartRequestWire>(bounded)
                .map(Into::into)
                .map_err(|_| Error::InvalidInput)
                .and_then(|request| {
                    validate_runner_start_request_shape(&request)?;
                    Ok(request)
                })
        })
    }

    /// Check the supplied bytes against the declared nonzero size and SHA-256.
    /// The bytes are read only for hashing and are never retained by this type.
    pub fn validate_input_bytes(&self, input: &[u8]) -> Result<()> {
        let input_size = u64::try_from(input.len()).map_err(|_| Error::InvalidInput)?;
        if self.input_size_bytes == 0
            || self.input_size_bytes > MAX_RUNNER_START_INPUT_BYTES
            || input_size != self.input_size_bytes
        {
            return Err(Error::InvalidInput);
        }

        let digest = ring::digest::digest(&ring::digest::SHA256, input);
        let mut encoded = String::with_capacity("sha256:".len() + digest.as_ref().len() * 2);
        encoded.push_str("sha256:");
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for byte in digest.as_ref() {
            encoded.push(HEX[usize::from(byte >> 4)] as char);
            encoded.push(HEX[usize::from(byte & 0x0f)] as char);
        }
        if self.input_digest.as_str() != encoded {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }

    /// Return an opaque receipt only after stable claim shape and the exact
    /// supplied input byte length/SHA-256 have both been checked.
    pub fn validate_input_bundle(&self, input: &[u8]) -> Result<ValidatedRunnerStartRequest> {
        validate_runner_start_request_shape(self)?;
        self.validate_input_bytes(input)?;
        Ok(ValidatedRunnerStartRequest {
            request: self.clone(),
        })
    }
}

fn parse_bounded_runner_start_frame_with(
    frame: &[u8],
    deserialize: impl FnOnce(&[u8]) -> Result<RunnerStartRequest>,
) -> Result<RunnerStartRequest> {
    if frame.len() > MAX_RUNNER_START_REQUEST_BYTES {
        return Err(Error::InvalidInput);
    }
    deserialize(frame)
}

/// A future mapping must be compiled into the core-owned catalog after an
/// operator-approved immutable image and policy are provisioned. No caller or
/// runtime configuration can currently add entries.
fn trusted_static_policy_catalog() -> &'static [RunnerStaticPolicy] {
    &[]
}

fn resolve_request_with_static_policies(
    request: &RunnerStartRequest,
    static_policies: &[RunnerStaticPolicy],
    now_unix_seconds: u64,
) -> Result<RunnerPolicyBinding> {
    validate_runner_start_request_shape(request)?;
    if request.issued_at_unix_seconds > now_unix_seconds
        || request.expires_at_unix_seconds <= now_unix_seconds
        || static_policies.len() > MAX_STATIC_RUNNER_POLICIES
    {
        return Err(Error::InvalidInput);
    }

    let mut selected = None;
    let mut policy_id_present = false;
    for policy in static_policies {
        if policy.policy_id == request.policy_id {
            policy_id_present = true;
        }
        if policy.policy_id == request.policy_id
            && policy.resource_class == request.resource_class
            && policy.network_policy == request.network_policy
        {
            if selected.is_some() {
                return Err(Error::Conflict);
            }
            selected = Some(policy);
        }
    }
    let policy = selected.ok_or(if policy_id_present {
        Error::Unauthorized
    } else {
        Error::DriverUnavailable
    })?;

    Ok(RunnerPolicyBinding {
        policy_id: policy.policy_id,
        resource_class: policy.resource_class,
        network_policy: policy.network_policy,
        image_digest: policy.image_digest.clone(),
        input_digest: request.input_digest.clone(),
        input_size_bytes: request.input_size_bytes,
        max_output_bytes: request.max_output_bytes,
    })
}

/// Reject stable contract violations before a parsed request can be handed to
/// a future transport or broker. Freshness against wall-clock time and policy
/// authorization remain separate checks in the resolver.
fn validate_runner_start_request_shape(request: &RunnerStartRequest) -> Result<()> {
    if request.version != 1
        || request.idempotency_key.is_nil()
        || request.organization_id.is_nil()
        || request.task_id.is_nil()
        || request.attempt_id.is_nil()
        || request.profile_id.is_nil()
        || request.input_size_bytes == 0
        || request.input_size_bytes > MAX_RUNNER_START_INPUT_BYTES
        || request.max_output_bytes == 0
        || request.max_output_bytes > MAX_RUNNER_START_OUTPUT_BYTES
        || request.expires_at_unix_seconds <= request.issued_at_unix_seconds
        || request
            .expires_at_unix_seconds
            .checked_sub(request.issued_at_unix_seconds)
            .is_none_or(|ttl| ttl > MAX_RUNNER_LEASE_TTL_SECONDS)
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

/*
 * Request contract consumers intentionally have no mechanism to supply a
 * policy list; only private core-owned entries can resolve successfully.
 * The request and policy match remain non-executable metadata.
 */
impl RunnerStartRequest {
    #[cfg(test)]
    fn resolve_with_test_policy_fixture(
        &self,
        static_policies: &[RunnerStaticPolicy],
        now_unix_seconds: u64,
    ) -> Result<RunnerPolicyBinding> {
        resolve_request_with_static_policies(self, static_policies, now_unix_seconds)
    }
}

/// Canonical wire representation for the hash of validated start claims.
/// A broker must compute this itself from its strict request type; accepting
/// this shape alone is not authorization or evidence that claims were checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RunnerClaimsFingerprint(String);

impl RunnerClaimsFingerprint {
    pub fn parse(value: &str) -> Result<Self> {
        let Some(hex) = value.strip_prefix("sha256:") else {
            return Err(Error::InvalidInput);
        };
        if hex.len() != 64
            || !hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::InvalidInput);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for RunnerClaimsFingerprint {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(D::Error::custom)
    }
}

/// Payload that a separately trusted issuer signs for a broker.
/// This claims struct contains no signing key or authorization policy.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerCapabilityClaims {
    /// Version 2 adds the execution-attempt binding to the signed scope.
    pub version: u16,
    /// Stable identifier of the one intended broker instance.
    pub audience: Uuid,
    /// Unique token identifier; single-use/revocation requires a durable broker ledger.
    pub jti: Uuid,
    pub organization_id: Uuid,
    pub task_id: Uuid,
    /// Exact durable execution attempt started for this task/profile.
    pub attempt_id: Uuid,
    pub profile_id: Uuid,
    pub request_fingerprint: RunnerClaimsFingerprint,
    pub policy_id: RunnerPolicyId,
    pub issued_at_unix_seconds: u64,
    pub expires_at_unix_seconds: u64,
}

impl fmt::Debug for RunnerCapabilityClaims {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunnerCapabilityClaims")
            .field("version", &self.version)
            .field("policy_id", &self.policy_id)
            .field("claims", &"[REDACTED]")
            .finish()
    }
}

impl RunnerCapabilityClaims {
    /// Check claim shape, broker audience, expected request binding, and time.
    /// This does not verify a signature or prove that any field was authorized.
    pub fn validate_for(
        &self,
        expected_audience: Uuid,
        expected_request_fingerprint: &RunnerClaimsFingerprint,
        now_unix_seconds: u64,
    ) -> Result<()> {
        if self.version != 2
            || expected_audience.is_nil()
            || self.audience.is_nil()
            || self.jti.is_nil()
            || self.organization_id.is_nil()
            || self.task_id.is_nil()
            || self.attempt_id.is_nil()
            || self.profile_id.is_nil()
            || self.expires_at_unix_seconds <= self.issued_at_unix_seconds
            || self
                .expires_at_unix_seconds
                .checked_sub(self.issued_at_unix_seconds)
                .is_none_or(|ttl| ttl > MAX_RUNNER_LEASE_TTL_SECONDS)
            || self.issued_at_unix_seconds > now_unix_seconds
            || self.expires_at_unix_seconds <= now_unix_seconds
        {
            return Err(Error::InvalidInput);
        }
        if self.audience != expected_audience
            || &self.request_fingerprint != expected_request_fingerprint
        {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}

const RUNNER_CAPABILITY_DOMAIN: &[u8] = b"botbook-runner-capability-v2\0";

/// Canonical lower-case hexadecimal Ed25519 signature (64 bytes / 128 hex chars).
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RunnerCapabilitySignature(String);

impl fmt::Debug for RunnerCapabilitySignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("RunnerCapabilitySignature")
            .field(&"[REDACTED]")
            .finish()
    }
}

impl RunnerCapabilitySignature {
    pub fn parse(value: &str) -> Result<Self> {
        if value.len() != 128
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::InvalidInput);
        }
        Ok(Self(value.to_owned()))
    }

    fn decode(&self) -> Result<[u8; 64]> {
        let mut output = [0_u8; 64];
        let bytes = self.0.as_bytes();
        if bytes.len() != 128 {
            return Err(Error::InvalidInput);
        }
        for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
            output[index] = (hex_nibble(pair[0])? << 4) | hex_nibble(pair[1])?;
        }
        Ok(output)
    }
}

impl<'de> Deserialize<'de> for RunnerCapabilitySignature {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(D::Error::custom)
    }
}

fn hex_nibble(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(Error::InvalidInput),
    }
}

fn capability_message(key_id: Uuid, claims: &RunnerCapabilityClaims) -> Result<Vec<u8>> {
    let claims_json = serde_json::to_vec(claims).map_err(|_| Error::InvalidInput)?;
    let mut message = Vec::with_capacity(
        RUNNER_CAPABILITY_DOMAIN.len() + key_id.as_bytes().len() + claims_json.len(),
    );
    message.extend_from_slice(RUNNER_CAPABILITY_DOMAIN);
    message.extend_from_slice(key_id.as_bytes());
    message.extend_from_slice(&claims_json);
    Ok(message)
}

/// Detached signature envelope. The key ID is checked against the operator's
/// pinned key selection; the envelope cannot select its own verification key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedRunnerCapability {
    pub key_id: Uuid,
    pub claims: RunnerCapabilityClaims,
    pub signature: RunnerCapabilitySignature,
}

impl fmt::Debug for SignedRunnerCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedRunnerCapability")
            .field("contents", &"[REDACTED]")
            .finish()
    }
}

impl SignedRunnerCapability {
    /// Verify claims and their domain-separated canonical JSON bytes against
    /// the operator-configured pinned Ed25519 key. This does not establish
    /// where that key came from or whether its issuer is independently trusted.
    pub fn verify_for(
        &self,
        expected_key_id: Uuid,
        pinned_public_key: &[u8; 32],
        expected_audience: Uuid,
        expected_request_fingerprint: &RunnerClaimsFingerprint,
        now_unix_seconds: u64,
    ) -> Result<&RunnerCapabilityClaims> {
        if expected_key_id.is_nil() || self.key_id != expected_key_id {
            return Err(Error::Unauthorized);
        }

        let message = capability_message(self.key_id, &self.claims)?;

        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pinned_public_key)
            .verify(&message, &self.signature.decode()?)
            .map_err(|_| Error::Unauthorized)?;
        self.claims.validate_for(
            expected_audience,
            expected_request_fingerprint,
            now_unix_seconds,
        )?;
        Ok(&self.claims)
    }
}

/// Operations that may use an operation grant. Start capabilities are a
/// separate type and cannot authorize Status or Stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerLeaseOperation {
    Status,
    Stop,
}

/// Exact lease identity expected by a future broker operation handler.
/// This is supplied by trusted broker/store state, never by the grant itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerLeaseOperationContext {
    pub audience: Uuid,
    pub organization_id: Uuid,
    pub task_id: Uuid,
    pub attempt_id: Uuid,
    pub profile_id: Uuid,
    pub lease_id: Uuid,
    pub operation: RunnerLeaseOperation,
    pub expected_revision: u64,
}

/// Strict claims for one Status or Stop authorization. These claims do not
/// establish that the signer is trusted or that the lease is still active.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerLeaseOperationClaims {
    pub version: u16,
    pub audience: Uuid,
    pub jti: Uuid,
    pub organization_id: Uuid,
    pub task_id: Uuid,
    pub attempt_id: Uuid,
    pub profile_id: Uuid,
    pub lease_id: Uuid,
    pub operation: RunnerLeaseOperation,
    pub expected_revision: u64,
    pub issued_at_unix_seconds: u64,
    pub expires_at_unix_seconds: u64,
}

impl std::fmt::Debug for RunnerLeaseOperationClaims {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RunnerLeaseOperationClaims")
            .field("claims", &"[REDACTED]")
            .finish()
    }
}

impl RunnerLeaseOperationClaims {
    fn validate_for(
        &self,
        expected: &RunnerLeaseOperationContext,
        now_unix_seconds: u64,
    ) -> Result<()> {
        if self.version != 1
            || self.audience.is_nil()
            || self.jti.is_nil()
            || self.organization_id.is_nil()
            || self.task_id.is_nil()
            || self.attempt_id.is_nil()
            || self.profile_id.is_nil()
            || self.lease_id.is_nil()
            || self.expires_at_unix_seconds <= self.issued_at_unix_seconds
            || self
                .expires_at_unix_seconds
                .checked_sub(self.issued_at_unix_seconds)
                .is_none_or(|ttl| ttl > MAX_RUNNER_LEASE_TTL_SECONDS)
            || self.issued_at_unix_seconds > now_unix_seconds
            || self.expires_at_unix_seconds <= now_unix_seconds
        {
            return Err(Error::InvalidInput);
        }
        if expected.audience.is_nil()
            || expected.organization_id.is_nil()
            || expected.task_id.is_nil()
            || expected.attempt_id.is_nil()
            || expected.profile_id.is_nil()
            || expected.lease_id.is_nil()
        {
            return Err(Error::InvalidInput);
        }
        if self.audience != expected.audience
            || self.organization_id != expected.organization_id
            || self.task_id != expected.task_id
            || self.attempt_id != expected.attempt_id
            || self.profile_id != expected.profile_id
            || self.lease_id != expected.lease_id
            || self.operation != expected.operation
            || self.expected_revision != expected.expected_revision
        {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}

const RUNNER_OPERATION_GRANT_DOMAIN: &[u8] = b"botbook-runner-operation-grant-v1\0";

fn operation_grant_message(key_id: Uuid, claims: &RunnerLeaseOperationClaims) -> Result<Vec<u8>> {
    let claims_json = serde_json::to_vec(claims).map_err(|_| Error::InvalidInput)?;
    let mut message = Vec::with_capacity(
        RUNNER_OPERATION_GRANT_DOMAIN.len() + key_id.as_bytes().len() + claims_json.len(),
    );
    message.extend_from_slice(RUNNER_OPERATION_GRANT_DOMAIN);
    message.extend_from_slice(key_id.as_bytes());
    message.extend_from_slice(&claims_json);
    Ok(message)
}

/// Detached operation grant. The caller supplies the already pinned key and
/// exact current lease context; this type installs neither trust nor policy.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedRunnerLeaseOperationGrant {
    pub key_id: Uuid,
    pub claims: RunnerLeaseOperationClaims,
    pub signature: RunnerCapabilitySignature,
}

impl std::fmt::Debug for SignedRunnerLeaseOperationGrant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SignedRunnerLeaseOperationGrant")
            .field("key_id", &self.key_id)
            .field("claims", &"[REDACTED]")
            .field("signature", &"[REDACTED]")
            .finish()
    }
}

impl SignedRunnerLeaseOperationGrant {
    pub fn verify_for(
        &self,
        expected_key_id: Uuid,
        pinned_public_key: &[u8; 32],
        expected: &RunnerLeaseOperationContext,
        now_unix_seconds: u64,
    ) -> Result<&RunnerLeaseOperationClaims> {
        if expected_key_id.is_nil() || self.key_id != expected_key_id {
            return Err(Error::Unauthorized);
        }
        let message = operation_grant_message(self.key_id, &self.claims)?;
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pinned_public_key)
            .verify(&message, &self.signature.decode()?)
            .map_err(|_| Error::Unauthorized)?;
        self.claims.validate_for(expected, now_unix_seconds)?;
        Ok(&self.claims)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerLeaseStartRequest {
    pub version: u16,
    pub idempotency_key: Uuid,
    /// Hash from the strict canonical claims validator, not a caller-selected
    /// runtime image, command, environment, mount, or host path.
    pub claims_fingerprint: RunnerClaimsFingerprint,
    pub issued_at_unix_seconds: u64,
    pub expires_at_unix_seconds: u64,
}

impl RunnerLeaseStartRequest {
    fn validate_shape(&self) -> Result<()> {
        if self.version != 1
            || self.idempotency_key.is_nil()
            || self.expires_at_unix_seconds <= self.issued_at_unix_seconds
            || self
                .expires_at_unix_seconds
                .checked_sub(self.issued_at_unix_seconds)
                .is_none_or(|ttl| ttl > MAX_RUNNER_LEASE_TTL_SECONDS)
        {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }

    fn validate_new_at(&self, now_unix_seconds: u64) -> Result<()> {
        self.validate_shape()?;
        if self.issued_at_unix_seconds > now_unix_seconds
            || self.expires_at_unix_seconds <= now_unix_seconds
        {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerLeaseState {
    Pending,
    Running,
    Stopped,
    Revoked,
    Expired,
}

impl RunnerLeaseState {
    fn is_active(self) -> bool {
        matches!(self, Self::Pending | Self::Running)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerLease {
    pub lease_id: Uuid,
    pub idempotency_key: Uuid,
    pub claims_fingerprint: RunnerClaimsFingerprint,
    pub issued_at_unix_seconds: u64,
    pub expires_at_unix_seconds: u64,
    pub state: RunnerLeaseState,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerLeaseStartDisposition {
    Created,
    Replayed,
}

impl RunnerLease {
    /// Apply a start against the one existing record for this idempotency key.
    /// A production broker must enforce uniqueness and persist this atomically.
    /// It should compute the fingerprint from validated claims itself.
    pub fn start_at(
        existing: Option<&Self>,
        request: &RunnerLeaseStartRequest,
        proposed_lease_id: Uuid,
        now_unix_seconds: u64,
    ) -> Result<(Self, RunnerLeaseStartDisposition)> {
        request.validate_shape()?;
        if let Some(existing) = existing {
            existing.validate_shape()?;
            if existing.idempotency_key != request.idempotency_key {
                return Err(Error::Conflict);
            }
            if existing.claims_fingerprint != request.claims_fingerprint
                || existing.issued_at_unix_seconds != request.issued_at_unix_seconds
                || existing.expires_at_unix_seconds != request.expires_at_unix_seconds
            {
                return Err(Error::Conflict);
            }
            return Ok((
                existing.expire_if_due(now_unix_seconds)?,
                RunnerLeaseStartDisposition::Replayed,
            ));
        }

        request.validate_new_at(now_unix_seconds)?;
        if proposed_lease_id.is_nil() {
            return Err(Error::InvalidInput);
        }
        Ok((
            Self {
                lease_id: proposed_lease_id,
                idempotency_key: request.idempotency_key,
                claims_fingerprint: request.claims_fingerprint.clone(),
                issued_at_unix_seconds: request.issued_at_unix_seconds,
                expires_at_unix_seconds: request.expires_at_unix_seconds,
                state: RunnerLeaseState::Pending,
                revision: 0,
            },
            RunnerLeaseStartDisposition::Created,
        ))
    }

    fn validate_shape(&self) -> Result<()> {
        if self.lease_id.is_nil()
            || self.idempotency_key.is_nil()
            || self.expires_at_unix_seconds <= self.issued_at_unix_seconds
            || self
                .expires_at_unix_seconds
                .checked_sub(self.issued_at_unix_seconds)
                .is_none_or(|ttl| ttl > MAX_RUNNER_LEASE_TTL_SECONDS)
        {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }

    fn expire_if_due(&self, now_unix_seconds: u64) -> Result<Self> {
        if self.state.is_active() && now_unix_seconds >= self.expires_at_unix_seconds {
            self.with_state(RunnerLeaseState::Expired)
        } else {
            Ok(self.clone())
        }
    }

    fn with_state(&self, state: RunnerLeaseState) -> Result<Self> {
        let revision = self.revision.checked_add(1).ok_or(Error::Conflict)?;
        Ok(Self {
            state,
            revision,
            ..self.clone()
        })
    }

    /// Reduce one lifecycle command at the broker's current time. Terminal
    /// stop/revoke/expiry operations are idempotent only for the same state;
    /// no transition revives a terminal lease.
    pub fn transition_at(
        &self,
        command: RunnerLeaseCommand,
        now_unix_seconds: u64,
    ) -> Result<Self> {
        self.validate_shape()?;
        if self.state.is_active() && now_unix_seconds >= self.expires_at_unix_seconds {
            return match command {
                RunnerLeaseCommand::MarkRunning => Err(Error::Conflict),
                RunnerLeaseCommand::Stop
                | RunnerLeaseCommand::Revoke
                | RunnerLeaseCommand::Expire => self.with_state(RunnerLeaseState::Expired),
            };
        }

        let next = match (self.state, command) {
            (RunnerLeaseState::Pending, RunnerLeaseCommand::MarkRunning)
            | (RunnerLeaseState::Running, RunnerLeaseCommand::MarkRunning) => {
                RunnerLeaseState::Running
            }
            (RunnerLeaseState::Pending | RunnerLeaseState::Running, RunnerLeaseCommand::Stop) => {
                RunnerLeaseState::Stopped
            }
            (RunnerLeaseState::Stopped, RunnerLeaseCommand::Stop) => return Ok(self.clone()),
            (RunnerLeaseState::Pending | RunnerLeaseState::Running, RunnerLeaseCommand::Revoke) => {
                RunnerLeaseState::Revoked
            }
            (RunnerLeaseState::Revoked, RunnerLeaseCommand::Revoke) => return Ok(self.clone()),
            (RunnerLeaseState::Pending | RunnerLeaseState::Running, RunnerLeaseCommand::Expire) => {
                return Err(Error::Conflict);
            }
            (RunnerLeaseState::Expired, RunnerLeaseCommand::Expire) => return Ok(self.clone()),
            (RunnerLeaseState::Expired, RunnerLeaseCommand::Stop | RunnerLeaseCommand::Revoke) => {
                return Ok(self.clone());
            }
            _ => return Err(Error::Conflict),
        };
        if next == self.state {
            Ok(self.clone())
        } else {
            self.with_state(next)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerLeaseCommand {
    MarkRunning,
    Stop,
    Revoke,
    Expire,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;
    use std::collections::HashMap;

    fn start_frame_rejects(value: &impl serde::Serialize) -> bool {
        serde_json::to_vec(value)
            .is_ok_and(|frame| RunnerStartRequest::parse_json_frame(&frame).is_err())
    }

    #[derive(Default)]
    struct FakeBroker {
        leases: HashMap<Uuid, RunnerLease>,
    }

    impl FakeBroker {
        fn start(
            &mut self,
            request: &RunnerLeaseStartRequest,
            proposed_lease_id: Uuid,
            now_unix_seconds: u64,
        ) -> Result<(RunnerLease, RunnerLeaseStartDisposition)> {
            let existing = self.leases.get(&request.idempotency_key);
            let (lease, disposition) =
                RunnerLease::start_at(existing, request, proposed_lease_id, now_unix_seconds)?;
            self.leases.insert(request.idempotency_key, lease.clone());
            Ok((lease, disposition))
        }
    }

    fn fingerprint(byte: char) -> RunnerClaimsFingerprint {
        RunnerClaimsFingerprint::parse(&format!("sha256:{}", byte.to_string().repeat(64)))
            .expect("canonical test fingerprint")
    }

    fn start_request() -> RunnerStartRequest {
        RunnerStartRequest {
            version: 1,
            idempotency_key: Uuid::new_v4(),
            organization_id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            attempt_id: Uuid::new_v4(),
            profile_id: Uuid::new_v4(),
            policy_id: RunnerPolicyId::BotTaskV1,
            resource_class: RunnerResourceClass::Small,
            network_policy: RunnerNetworkPolicy::Disabled,
            input_digest: RunnerSha256Digest::parse(&format!("sha256:{}", "a".repeat(64)))
                .expect("canonical test input digest"),
            input_size_bytes: 1,
            max_output_bytes: 1024,
            issued_at_unix_seconds: 100,
            expires_at_unix_seconds: 400,
        }
    }

    fn static_policy(
        policy_id: RunnerPolicyId,
        resource_class: RunnerResourceClass,
        image: char,
    ) -> RunnerStaticPolicy {
        RunnerStaticPolicy::new(
            policy_id,
            resource_class,
            RunnerNetworkPolicy::Disabled,
            RunnerSha256Digest::parse(&format!("sha256:{}", image.to_string().repeat(64)))
                .expect("canonical test image digest"),
        )
    }

    fn request(key: Uuid, digest: char) -> RunnerLeaseStartRequest {
        RunnerLeaseStartRequest {
            version: 1,
            idempotency_key: key,
            claims_fingerprint: fingerprint(digest),
            issued_at_unix_seconds: 100,
            expires_at_unix_seconds: 400,
        }
    }

    fn capability_claims(fingerprint: RunnerClaimsFingerprint) -> RunnerCapabilityClaims {
        RunnerCapabilityClaims {
            version: 2,
            audience: Uuid::new_v4(),
            jti: Uuid::new_v4(),
            organization_id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            attempt_id: Uuid::new_v4(),
            profile_id: Uuid::new_v4(),
            request_fingerprint: fingerprint,
            policy_id: RunnerPolicyId::BotTaskV1,
            issued_at_unix_seconds: 100,
            expires_at_unix_seconds: 400,
        }
    }

    fn signed_capability(
        seed: &[u8; 32],
        claims: RunnerCapabilityClaims,
    ) -> (SignedRunnerCapability, [u8; 32]) {
        let signer = Ed25519KeyPair::from_seed_unchecked(seed).expect("test Ed25519 seed");
        let key_id = Uuid::new_v4();
        let signature = signer.sign(&capability_message(key_id, &claims).expect("claims bytes"));
        let mut public_key = [0_u8; 32];
        public_key.copy_from_slice(signer.public_key().as_ref());
        let signature_hex = signature
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        (
            SignedRunnerCapability {
                key_id,
                claims,
                signature: RunnerCapabilitySignature::parse(&signature_hex)
                    .expect("canonical test signature"),
            },
            public_key,
        )
    }

    fn operation_context() -> RunnerLeaseOperationContext {
        RunnerLeaseOperationContext {
            audience: Uuid::new_v4(),
            organization_id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            attempt_id: Uuid::new_v4(),
            profile_id: Uuid::new_v4(),
            lease_id: Uuid::new_v4(),
            operation: RunnerLeaseOperation::Status,
            expected_revision: 3,
        }
    }

    fn operation_claims(context: &RunnerLeaseOperationContext) -> RunnerLeaseOperationClaims {
        RunnerLeaseOperationClaims {
            version: 1,
            audience: context.audience,
            jti: Uuid::new_v4(),
            organization_id: context.organization_id,
            task_id: context.task_id,
            attempt_id: context.attempt_id,
            profile_id: context.profile_id,
            lease_id: context.lease_id,
            operation: context.operation,
            expected_revision: context.expected_revision,
            issued_at_unix_seconds: 100,
            expires_at_unix_seconds: 400,
        }
    }

    #[test]
    fn runner_start_request_resolves_image_only_from_static_policy() {
        let mut request = start_request();
        request.input_digest = RunnerSha256Digest::parse(
            "sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881",
        )
        .expect("known SHA-256 digest for test byte");
        let policy = static_policy(RunnerPolicyId::BotTaskV1, RunnerResourceClass::Small, 'b');
        let serialized = serde_json::to_value(&request).expect("serialize request");
        assert!(serialized.get("image_digest").is_none());
        let validated = request
            .validate_input_bundle(b"x")
            .expect("input-bound validation receipt");
        assert!(matches!(
            validated.resolve_static_policy(100),
            Err(Error::DriverUnavailable)
        ));
        let resolved = request
            .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), 100)
            .expect("static policy resolves request");
        assert_eq!(resolved.image_digest, policy.image_digest);
        assert_eq!(resolved.policy_id, RunnerPolicyId::BotTaskV1);
        assert_eq!(resolved.resource_class, RunnerResourceClass::Small);
        assert_eq!(resolved.network_policy, RunnerNetworkPolicy::Disabled);

        let mut with_image_selection = serialized.as_object().expect("request object").clone();
        with_image_selection.insert(
            "image_digest".to_owned(),
            json!(format!("sha256:{}", "c".repeat(64))),
        );
        assert!(start_frame_rejects(&json!(with_image_selection)));

        let alternate_resource = static_policy(
            RunnerPolicyId::BotTaskV1,
            RunnerResourceClass::Standard,
            'd',
        );
        let mut standard_request = request.clone();
        standard_request.resource_class = RunnerResourceClass::Standard;
        let standard_resolved = standard_request
            .resolve_with_test_policy_fixture(std::slice::from_ref(&alternate_resource), 100)
            .expect("same policy resolves the distinct Standard tier");
        assert_eq!(
            standard_resolved.image_digest,
            alternate_resource.image_digest
        );
        assert_eq!(
            standard_resolved.resource_class,
            RunnerResourceClass::Standard
        );
        assert!(matches!(
            request
                .resolve_with_test_policy_fixture(std::slice::from_ref(&alternate_resource), 100),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            request.resolve_with_test_policy_fixture(&[], 100),
            Err(Error::DriverUnavailable)
        ));
        assert!(matches!(
            request.resolve_with_test_policy_fixture(&[policy.clone(), policy], 100),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn runner_start_json_rejects_oversized_frames_before_deserialization() {
        use std::cell::Cell;

        let request = start_request();
        let mut exact_boundary = serde_json::to_vec(&request).expect("serialize request");
        assert!(exact_boundary.len() < MAX_RUNNER_START_REQUEST_BYTES);
        exact_boundary.resize(MAX_RUNNER_START_REQUEST_BYTES, b' ');
        assert!(RunnerStartRequest::parse_json_frame(&exact_boundary).is_ok());

        let mut over_boundary = exact_boundary.clone();
        over_boundary.push(b' ');
        let deserializer_called = Cell::new(false);
        let result = parse_bounded_runner_start_frame_with(&over_boundary, |_| {
            deserializer_called.set(true);
            Ok(request)
        });
        assert!(matches!(result, Err(Error::InvalidInput)));
        assert!(!deserializer_called.get());
    }

    #[test]
    fn runner_start_json_parser_rejects_duplicate_and_unknown_fields() {
        let request = start_request();
        let serialized = serde_json::to_string(&request).expect("serialize request");
        let duplicate = serialized.replace("\"version\":1", "\"version\":1,\"version\":1");
        assert!(RunnerStartRequest::parse_json_frame(duplicate.as_bytes()).is_err());

        let mut unknown = serde_json::to_value(&request).expect("serialize request value");
        unknown["host_path"] = json!("/private");
        let unknown = serde_json::to_vec(&unknown).expect("serialize unknown field");
        assert!(RunnerStartRequest::parse_json_frame(&unknown).is_err());
    }

    #[test]
    fn runner_start_parser_rejects_invalid_claim_shape_before_policy_resolution() {
        let request = start_request();
        let mut invalid_requests = Vec::new();

        let mut invalid = request.clone();
        invalid.version = 2;
        invalid_requests.push(invalid);
        for field in 0..5 {
            let mut invalid = request.clone();
            match field {
                0 => invalid.idempotency_key = Uuid::nil(),
                1 => invalid.organization_id = Uuid::nil(),
                2 => invalid.task_id = Uuid::nil(),
                3 => invalid.attempt_id = Uuid::nil(),
                _ => invalid.profile_id = Uuid::nil(),
            }
            invalid_requests.push(invalid);
        }

        for size in [0, MAX_RUNNER_START_INPUT_BYTES + 1] {
            let mut invalid = request.clone();
            invalid.input_size_bytes = size;
            invalid_requests.push(invalid);
        }
        for size in [0, MAX_RUNNER_START_OUTPUT_BYTES + 1] {
            let mut invalid = request.clone();
            invalid.max_output_bytes = size;
            invalid_requests.push(invalid);
        }
        for (issued, expires) in [(100, 100), (100, 100 + MAX_RUNNER_LEASE_TTL_SECONDS + 1)] {
            let mut invalid = request.clone();
            invalid.issued_at_unix_seconds = issued;
            invalid.expires_at_unix_seconds = expires;
            invalid_requests.push(invalid);
        }

        for invalid in invalid_requests {
            let frame = serde_json::to_vec(&invalid).expect("serialize invalid request");
            assert!(RunnerStartRequest::parse_json_frame(&frame).is_err());
        }

        // A structurally valid but stale request remains parseable; only the
        // resolver can judge freshness because it receives the current time.
        let mut stale = request;
        stale.issued_at_unix_seconds = 1;
        stale.expires_at_unix_seconds = 2;
        let frame = serde_json::to_vec(&stale).expect("serialize stale request");
        assert!(RunnerStartRequest::parse_json_frame(&frame).is_ok());
    }

    #[test]
    fn runner_start_input_bytes_require_exact_sha256_and_size() {
        let mut request = start_request();
        request.input_digest = RunnerSha256Digest::parse(
            "sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881",
        )
        .expect("known SHA-256 digest for test byte");
        request.input_size_bytes = 1;
        assert!(request.validate_input_bytes(b"x").is_ok());
        assert!(matches!(
            request.validate_input_bytes(b"y"),
            Err(Error::InvalidInput)
        ));

        let mut wrong_size = request.clone();
        wrong_size.input_size_bytes = 2;
        assert!(matches!(
            wrong_size.validate_input_bytes(b"x"),
            Err(Error::InvalidInput)
        ));
        for declared_size in [0, MAX_RUNNER_START_INPUT_BYTES + 1] {
            let mut invalid_size = request.clone();
            invalid_size.input_size_bytes = declared_size;
            assert!(matches!(
                invalid_size.validate_input_bytes(b"x"),
                Err(Error::InvalidInput)
            ));
        }
    }

    #[test]
    fn runner_start_input_bundle_receipt_requires_matching_shape_digest_and_size() {
        let mut request = start_request();
        request.input_digest = RunnerSha256Digest::parse(
            "sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881",
        )
        .expect("known SHA-256 digest for test byte");
        assert!(request.validate_input_bundle(b"x").is_ok());
        assert!(matches!(
            request.validate_input_bundle(b"y"),
            Err(Error::InvalidInput)
        ));

        request.input_size_bytes = 2;
        assert!(matches!(
            request.validate_input_bundle(b"x"),
            Err(Error::InvalidInput)
        ));

        request.input_size_bytes = 1;
        request.task_id = Uuid::nil();
        assert!(matches!(
            request.validate_input_bundle(b"x"),
            Err(Error::InvalidInput)
        ));
    }

    #[test]
    fn runner_start_json_rejects_execution_fields_unknown_enums_and_duplicates() {
        let request = start_request();
        let value = serde_json::to_value(&request).expect("serialize request");
        let object = value.as_object().expect("request object").clone();
        for (field, field_value) in [
            ("command", json!("sh -c id")),
            ("argv", json!(["sh", "-c", "id"])),
            ("image", json!("example:latest")),
            ("image_digest", json!(format!("sha256:{}", "f".repeat(64)))),
            ("environment", json!({"TOKEN":"secret"})),
            ("secrets", json!(["profile-key"])),
            ("mounts", json!([{"source":"/host"}])),
            ("path", json!("/host/path")),
            ("devices", json!(["/dev/gpu0"])),
            ("ports", json!([8080])),
            ("network", json!("host")),
            ("cpu_limit", json!(999999)),
            ("memory_limit_bytes", json!(u64::MAX)),
            ("pids_limit", json!(u64::MAX)),
            ("privileged", json!(true)),
            ("docker_socket", json!("/var/run/docker.sock")),
        ] {
            let mut extra = object.clone();
            extra.insert(field.to_owned(), field_value);
            assert!(start_frame_rejects(&json!(extra)));
        }

        let text = serde_json::to_string(&value).expect("serialize request JSON");
        let duplicate_version = text.replace("\"version\":1", "\"version\":1,\"version\":1");
        assert!(RunnerStartRequest::parse_json_frame(duplicate_version.as_bytes()).is_err());
        let resource_field = format!(
            "\"resource_class\":{}",
            serde_json::to_string(&RunnerResourceClass::Small).expect("resource JSON")
        );
        let duplicate_resource = text.replacen(
            &resource_field,
            &format!("{resource_field},{resource_field}"),
            1,
        );
        assert!(RunnerStartRequest::parse_json_frame(duplicate_resource.as_bytes()).is_err());

        let mut invalid_policy = value.clone();
        invalid_policy["policy_id"] = json!("arbitrary");
        assert!(start_frame_rejects(&invalid_policy));
        let mut invalid_resource = value.clone();
        invalid_resource["resource_class"] = json!("unbounded");
        assert!(start_frame_rejects(&invalid_resource));
        let mut enabled_network = value;
        enabled_network["network_policy"] = json!("host");
        assert!(start_frame_rejects(&enabled_network));

        for digest in [
            "ollama:latest".to_owned(),
            format!("sha256:{}", "A".repeat(64)),
            format!("sha256:{}", "g".repeat(64)),
            format!("sha256:{}", "0".repeat(63)),
        ] {
            assert!(RunnerSha256Digest::parse(&digest).is_err());
        }
    }

    #[test]
    fn runner_start_request_enforces_size_expiry_and_scope_bounds() {
        let policy = static_policy(RunnerPolicyId::BotTaskV1, RunnerResourceClass::Small, 'e');
        let mut request = start_request();
        request.input_size_bytes = MAX_RUNNER_START_INPUT_BYTES;
        request.max_output_bytes = MAX_RUNNER_START_OUTPUT_BYTES;
        assert!(
            request
                .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), 100)
                .is_ok()
        );

        let mut max_ttl = start_request();
        max_ttl.expires_at_unix_seconds =
            max_ttl.issued_at_unix_seconds + MAX_RUNNER_LEASE_TTL_SECONDS;
        assert!(
            max_ttl
                .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), 100)
                .is_ok()
        );

        for input_size in [0, MAX_RUNNER_START_INPUT_BYTES + 1] {
            let mut invalid = start_request();
            invalid.input_size_bytes = input_size;
            assert!(
                invalid
                    .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), 100)
                    .is_err()
            );
        }
        for output_size in [0, MAX_RUNNER_START_OUTPUT_BYTES + 1] {
            let mut invalid = start_request();
            invalid.max_output_bytes = output_size;
            assert!(
                invalid
                    .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), 100)
                    .is_err()
            );
        }
        for (issued, expires, now) in [
            (100, 100, 100),
            (101, 200, 100),
            (100, 701, 100),
            (100, 200, 200),
        ] {
            let mut invalid = start_request();
            invalid.issued_at_unix_seconds = issued;
            invalid.expires_at_unix_seconds = expires;
            assert!(
                invalid
                    .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), now)
                    .is_err()
            );
        }

        let mut nil_profile = start_request();
        nil_profile.profile_id = Uuid::nil();
        assert!(
            nil_profile
                .resolve_with_test_policy_fixture(std::slice::from_ref(&policy), 100)
                .is_err()
        );

        let too_many_policies = vec![policy; MAX_STATIC_RUNNER_POLICIES + 1];
        assert!(
            start_request()
                .resolve_with_test_policy_fixture(&too_many_policies, 100)
                .is_err()
        );
    }

    #[test]
    fn operation_grant_signing_bytes_are_stable_and_domain_separated() {
        let key_id = Uuid::from_u128(8);
        let claims = RunnerLeaseOperationClaims {
            version: 1,
            audience: Uuid::from_u128(1),
            jti: Uuid::from_u128(2),
            organization_id: Uuid::from_u128(3),
            task_id: Uuid::from_u128(4),
            attempt_id: Uuid::from_u128(5),
            profile_id: Uuid::from_u128(6),
            lease_id: Uuid::from_u128(7),
            operation: RunnerLeaseOperation::Stop,
            expected_revision: 0,
            issued_at_unix_seconds: 100,
            expires_at_unix_seconds: 400,
        };
        let message = operation_grant_message(key_id, &claims).expect("operation message");

        let mut expected = b"botbook-runner-operation-grant-v1\0".to_vec();
        expected.extend_from_slice(key_id.as_bytes());
        expected.extend_from_slice(
            br#"{"version":1,"audience":"00000000-0000-0000-0000-000000000001","jti":"00000000-0000-0000-0000-000000000002","organization_id":"00000000-0000-0000-0000-000000000003","task_id":"00000000-0000-0000-0000-000000000004","attempt_id":"00000000-0000-0000-0000-000000000005","profile_id":"00000000-0000-0000-0000-000000000006","lease_id":"00000000-0000-0000-0000-000000000007","operation":"stop","expected_revision":0,"issued_at_unix_seconds":100,"expires_at_unix_seconds":400}"#,
        );
        assert_eq!(message, expected);

        let start_claims = capability_claims(fingerprint('a'));
        let start_message = capability_message(key_id, &start_claims).expect("start message");
        assert_ne!(message, start_message);
        assert!(message.starts_with(RUNNER_OPERATION_GRANT_DOMAIN));
        assert!(start_message.starts_with(RUNNER_CAPABILITY_DOMAIN));
    }

    fn signed_operation_grant(
        seed: &[u8; 32],
        claims: RunnerLeaseOperationClaims,
    ) -> (SignedRunnerLeaseOperationGrant, [u8; 32]) {
        let signer = Ed25519KeyPair::from_seed_unchecked(seed).expect("test Ed25519 seed");
        let key_id = Uuid::new_v4();
        let signature =
            signer.sign(&operation_grant_message(key_id, &claims).expect("operation claim bytes"));
        let mut public_key = [0_u8; 32];
        public_key.copy_from_slice(signer.public_key().as_ref());
        let signature_hex = signature
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        (
            SignedRunnerLeaseOperationGrant {
                key_id,
                claims,
                signature: RunnerCapabilitySignature::parse(&signature_hex)
                    .expect("canonical test signature"),
            },
            public_key,
        )
    }

    fn assert_tampered_claim_rejected(
        mut signed: SignedRunnerCapability,
        public_key: &[u8; 32],
        mutate: impl FnOnce(&mut RunnerCapabilityClaims),
    ) -> bool {
        mutate(&mut signed.claims);
        let audience = signed.claims.audience;
        let expected_fingerprint = signed.claims.request_fingerprint.clone();
        matches!(
            signed.verify_for(
                signed.key_id,
                public_key,
                audience,
                &expected_fingerprint,
                399
            ),
            Err(Error::Unauthorized)
        )
    }

    fn created(request: &RunnerLeaseStartRequest) -> RunnerLease {
        RunnerLease::start_at(None, request, Uuid::new_v4(), 100)
            .expect("lease start")
            .0
    }

    #[test]
    fn capability_claims_bind_audience_request_scope_and_short_validity() {
        let expected_fingerprint = fingerprint('a');
        let claims = capability_claims(expected_fingerprint.clone());
        assert!(
            claims
                .validate_for(claims.audience, &expected_fingerprint, 399)
                .is_ok()
        );
        assert!(matches!(
            claims.validate_for(Uuid::new_v4(), &expected_fingerprint, 399),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            claims.validate_for(claims.audience, &fingerprint('b'), 399),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            claims.validate_for(claims.audience, &expected_fingerprint, 400),
            Err(Error::InvalidInput)
        ));

        let mut future = claims.clone();
        future.issued_at_unix_seconds = 401;
        future.expires_at_unix_seconds = 500;
        assert!(matches!(
            future.validate_for(future.audience, &expected_fingerprint, 400),
            Err(Error::InvalidInput)
        ));

        let mut long_lived = claims;
        long_lived.expires_at_unix_seconds = 701;
        assert!(matches!(
            long_lived.validate_for(long_lived.audience, &expected_fingerprint, 399),
            Err(Error::InvalidInput)
        ));
    }

    #[test]
    fn capability_claim_schema_rejects_unknown_and_duplicate_fields() {
        let claims = capability_claims(fingerprint('b'));
        let value = serde_json::to_value(&claims).unwrap();
        let mut legacy_shape = value.clone();
        legacy_shape.as_object_mut().unwrap().remove("attempt_id");
        assert!(serde_json::from_value::<RunnerCapabilityClaims>(legacy_shape).is_err());
        let mut extra = value.as_object().unwrap().clone();
        extra.insert("command".to_owned(), json!("sh -c id"));
        extra.insert("secret".to_owned(), json!("not-a-capability-field"));
        assert!(serde_json::from_value::<RunnerCapabilityClaims>(json!(extra)).is_err());

        let text = serde_json::to_string(&value).unwrap();
        let duplicate = text.replace("\"version\":2", "\"version\":2,\"version\":2");
        assert!(serde_json::from_str::<RunnerCapabilityClaims>(&duplicate).is_err());
        assert!(
            serde_json::from_value::<RunnerCapabilityClaims>(json!({
                "version": 1,
                "audience": Uuid::new_v4(),
                "jti": Uuid::new_v4(),
                "organization_id": Uuid::new_v4(),
                "task_id": Uuid::new_v4(),
                "profile_id": Uuid::new_v4(),
                "request_fingerprint": fingerprint('c'),
                "policy_id": "arbitrary_policy",
                "issued_at_unix_seconds": 100,
                "expires_at_unix_seconds": 400
            }))
            .is_err()
        );

        let mut unknown_policy = value.as_object().unwrap().clone();
        unknown_policy.insert("policy_id".to_owned(), json!("unlisted_policy"));
        assert!(serde_json::from_value::<RunnerCapabilityClaims>(json!(unknown_policy)).is_err());
    }

    #[test]
    fn signed_capability_checks_pinned_key_and_rejects_tampering() {
        let expected_fingerprint = fingerprint('d');
        let claims = capability_claims(expected_fingerprint.clone());
        let audience = claims.audience;
        let (signed, public_key) = signed_capability(&[7_u8; 32], claims);
        assert!(
            signed
                .verify_for(
                    signed.key_id,
                    &public_key,
                    audience,
                    &expected_fingerprint,
                    399
                )
                .is_ok()
        );

        assert!(matches!(
            signed.verify_for(
                signed.key_id,
                &[8_u8; 32],
                audience,
                &expected_fingerprint,
                399
            ),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            signed.verify_for(
                Uuid::new_v4(),
                &public_key,
                audience,
                &expected_fingerprint,
                399
            ),
            Err(Error::Unauthorized)
        ));

        let mut tampered = signed.clone();
        tampered.claims.task_id = Uuid::new_v4();
        assert!(matches!(
            tampered.verify_for(
                signed.key_id,
                &public_key,
                audience,
                &expected_fingerprint,
                399
            ),
            Err(Error::Unauthorized)
        ));

        let mut changed_attempt = signed.clone();
        changed_attempt.claims.attempt_id = Uuid::new_v4();
        assert!(matches!(
            changed_attempt.verify_for(
                signed.key_id,
                &public_key,
                audience,
                &expected_fingerprint,
                399
            ),
            Err(Error::Unauthorized)
        ));

        let mut invalid_signature = signed.clone();
        let mut hex = invalid_signature.signature.0.clone();
        let replacement = if hex.ends_with('0') { '1' } else { '0' };
        hex.pop();
        hex.push(replacement);
        invalid_signature.signature = RunnerCapabilitySignature::parse(&hex).unwrap();
        assert!(matches!(
            invalid_signature.verify_for(
                signed.key_id,
                &public_key,
                audience,
                &expected_fingerprint,
                399
            ),
            Err(Error::Unauthorized)
        ));
    }

    #[test]
    fn signed_capability_rejects_tampering_for_each_signed_claim() {
        let expected_fingerprint = fingerprint('d');
        let claims = capability_claims(expected_fingerprint);
        let (signed, public_key) = signed_capability(&[13_u8; 32], claims);
        struct ClaimMutation {
            field: &'static str,
            apply: fn(&mut RunnerCapabilityClaims),
        }
        let mutations = [
            ClaimMutation {
                field: "audience",
                apply: |claims| claims.audience = Uuid::new_v4(),
            },
            ClaimMutation {
                field: "organization_id",
                apply: |claims| claims.organization_id = Uuid::new_v4(),
            },
            ClaimMutation {
                field: "task_id",
                apply: |claims| claims.task_id = Uuid::new_v4(),
            },
            ClaimMutation {
                field: "attempt_id",
                apply: |claims| claims.attempt_id = Uuid::new_v4(),
            },
            ClaimMutation {
                field: "profile_id",
                apply: |claims| claims.profile_id = Uuid::new_v4(),
            },
            ClaimMutation {
                field: "jti",
                apply: |claims| claims.jti = Uuid::new_v4(),
            },
            ClaimMutation {
                field: "request_fingerprint",
                apply: |claims| claims.request_fingerprint = fingerprint('f'),
            },
            ClaimMutation {
                field: "issued_at_unix_seconds",
                apply: |claims| claims.issued_at_unix_seconds += 1,
            },
            ClaimMutation {
                field: "expires_at_unix_seconds",
                apply: |claims| claims.expires_at_unix_seconds += 1,
            },
        ];

        for mutation in mutations {
            assert!(
                assert_tampered_claim_rejected(signed.clone(), &public_key, mutation.apply),
                "tampered claim was accepted: {}",
                mutation.field
            );
        }
    }

    #[test]
    fn signed_capability_debug_redacts_signature_and_claim_identifiers() {
        let expected_fingerprint = fingerprint('a');
        let claims = capability_claims(expected_fingerprint.clone());
        let identifiers = [
            claims.audience,
            claims.jti,
            claims.organization_id,
            claims.task_id,
            claims.attempt_id,
            claims.profile_id,
        ];
        let (signed, _) = signed_capability(&[21_u8; 32], claims);
        let key_id = signed.key_id;
        let signature = signed.signature.0.clone();

        let signature_debug = format!("{:?}", signed.signature);
        let capability_debug = format!("{signed:?}");
        assert!(!signature_debug.contains(&signature));
        assert!(!capability_debug.contains(&signature));
        assert!(!capability_debug.contains(&key_id.to_string()));
        assert!(!capability_debug.contains(expected_fingerprint.as_str()));
        for identifier in identifiers {
            assert!(!capability_debug.contains(&identifier.to_string()));
        }
        assert!(capability_debug.contains("REDACTED"));
    }

    #[test]
    fn signed_capability_rejects_invalid_times_and_signature_encoding() {
        let expected_fingerprint = fingerprint('e');
        let claims = capability_claims(expected_fingerprint.clone());
        let audience = claims.audience;
        let (signed, public_key) = signed_capability(&[9_u8; 32], claims);
        assert!(matches!(
            signed.verify_for(
                signed.key_id,
                &public_key,
                audience,
                &expected_fingerprint,
                400
            ),
            Err(Error::InvalidInput)
        ));

        let mut future_claims = signed.claims.clone();
        future_claims.issued_at_unix_seconds = 401;
        future_claims.expires_at_unix_seconds = 500;
        let (future, future_key) = signed_capability(&[9_u8; 32], future_claims);
        assert!(matches!(
            future.verify_for(
                future.key_id,
                &future_key,
                audience,
                &expected_fingerprint,
                400
            ),
            Err(Error::InvalidInput)
        ));
        assert!(RunnerCapabilitySignature::parse(&"a".repeat(127)).is_err());
        assert!(RunnerCapabilitySignature::parse(&"A".repeat(128)).is_err());
    }

    #[test]
    fn operation_grant_checks_exact_status_stop_scope_and_pinned_key() {
        let expected = operation_context();
        let claims = operation_claims(&expected);
        let (grant, public_key) = signed_operation_grant(&[31_u8; 32], claims);
        assert!(
            grant
                .verify_for(grant.key_id, &public_key, &expected, 399)
                .is_ok()
        );

        let wrong_key =
            Ed25519KeyPair::from_seed_unchecked(&[32_u8; 32]).expect("test Ed25519 seed");
        let mut wrong_public_key = [0_u8; 32];
        wrong_public_key.copy_from_slice(wrong_key.public_key().as_ref());
        let verification_error = grant
            .verify_for(grant.key_id, &wrong_public_key, &expected, 399)
            .expect_err("wrong pinned key must fail");
        let diagnostic = format!("{verification_error:?} {verification_error}");
        assert!(!diagnostic.contains(&grant.claims.jti.to_string()));
        assert!(!diagnostic.contains(grant.signature.0.as_str()));

        let mut tampered_jti = grant.clone();
        tampered_jti.claims.jti = Uuid::new_v4();
        assert!(
            tampered_jti
                .verify_for(grant.key_id, &public_key, &expected, 399)
                .is_err()
        );

        assert!(
            grant
                .verify_for(Uuid::new_v4(), &public_key, &expected, 399)
                .is_err()
        );

        let mut wrong_audience = expected.clone();
        wrong_audience.audience = Uuid::new_v4();
        let mut wrong_org = expected.clone();
        wrong_org.organization_id = Uuid::new_v4();
        let mut wrong_task = expected.clone();
        wrong_task.task_id = Uuid::new_v4();
        let mut wrong_attempt = expected.clone();
        wrong_attempt.attempt_id = Uuid::new_v4();
        let mut wrong_profile = expected.clone();
        wrong_profile.profile_id = Uuid::new_v4();
        let mut wrong_lease = expected.clone();
        wrong_lease.lease_id = Uuid::new_v4();
        let mut wrong_operation = expected.clone();
        wrong_operation.operation = RunnerLeaseOperation::Stop;
        let mut wrong_revision = expected.clone();
        wrong_revision.expected_revision += 1;

        for mismatched in [
            wrong_audience,
            wrong_org,
            wrong_task,
            wrong_attempt,
            wrong_profile,
            wrong_lease,
            wrong_operation,
            wrong_revision,
        ] {
            assert!(
                grant
                    .verify_for(grant.key_id, &public_key, &mismatched, 399)
                    .is_err()
            );
        }

        assert!(
            grant
                .verify_for(grant.key_id, &public_key, &expected, 400)
                .is_err()
        );

        let mut stop_context = expected.clone();
        stop_context.operation = RunnerLeaseOperation::Stop;
        let (stop_grant, stop_public_key) =
            signed_operation_grant(&[33_u8; 32], operation_claims(&stop_context));
        assert!(
            stop_grant
                .verify_for(stop_grant.key_id, &stop_public_key, &stop_context, 399)
                .is_ok()
        );

        let mut initial_revision_context = expected.clone();
        initial_revision_context.expected_revision = 0;
        let (initial_revision_grant, initial_revision_key) =
            signed_operation_grant(&[36_u8; 32], operation_claims(&initial_revision_context));
        assert!(
            initial_revision_grant
                .verify_for(
                    initial_revision_grant.key_id,
                    &initial_revision_key,
                    &initial_revision_context,
                    399
                )
                .is_ok()
        );

        let mut max_ttl_claims = operation_claims(&expected);
        max_ttl_claims.expires_at_unix_seconds = 700;
        let (max_ttl, max_ttl_key) = signed_operation_grant(&[38_u8; 32], max_ttl_claims);
        assert!(
            max_ttl
                .verify_for(max_ttl.key_id, &max_ttl_key, &expected, 100)
                .is_ok()
        );

        let mut future_claims = operation_claims(&expected);
        future_claims.issued_at_unix_seconds = 401;
        future_claims.expires_at_unix_seconds = 500;
        let (future_grant, future_key) = signed_operation_grant(&[34_u8; 32], future_claims);
        assert!(
            future_grant
                .verify_for(future_grant.key_id, &future_key, &expected, 400)
                .is_err()
        );

        let mut long_lived_claims = operation_claims(&expected);
        long_lived_claims.expires_at_unix_seconds = 701;
        let (long_lived, long_lived_key) = signed_operation_grant(&[35_u8; 32], long_lived_claims);
        assert!(
            long_lived
                .verify_for(long_lived.key_id, &long_lived_key, &expected, 399)
                .is_err()
        );

        let mut nil_jti_claims = operation_claims(&expected);
        nil_jti_claims.jti = Uuid::nil();
        let (nil_jti, nil_jti_key) = signed_operation_grant(&[37_u8; 32], nil_jti_claims);
        assert!(
            nil_jti
                .verify_for(nil_jti.key_id, &nil_jti_key, &expected, 399)
                .is_err()
        );

        for (issued, expires) in [(100, 100), (101, 100)] {
            let mut invalid_window = operation_claims(&expected);
            invalid_window.issued_at_unix_seconds = issued;
            invalid_window.expires_at_unix_seconds = expires;
            let (invalid_grant, invalid_key) = signed_operation_grant(&[39_u8; 32], invalid_window);
            assert!(
                invalid_grant
                    .verify_for(invalid_grant.key_id, &invalid_key, &expected, 100)
                    .is_err()
            );
        }
    }

    #[test]
    fn operation_grant_schema_is_strict_and_start_capability_cannot_be_reused() {
        let expected = operation_context();
        let (grant, _) = signed_operation_grant(&[41_u8; 32], operation_claims(&expected));
        let value = serde_json::to_value(&grant).expect("serialize test grant");
        let mut envelope = value.as_object().expect("object envelope").clone();
        let mut claims = envelope
            .get("claims")
            .and_then(serde_json::Value::as_object)
            .expect("claims object")
            .clone();
        claims.insert("command".to_owned(), json!("sh -c id"));
        claims.insert("secret".to_owned(), json!("not-a-grant-field"));
        envelope.insert("claims".to_owned(), json!(claims));
        assert!(
            serde_json::from_value::<SignedRunnerLeaseOperationGrant>(json!(envelope)).is_err()
        );

        let mut unknown_envelope = value.as_object().expect("object envelope").clone();
        unknown_envelope.insert("docker_socket".to_owned(), json!("/var/run/docker.sock"));
        assert!(
            serde_json::from_value::<SignedRunnerLeaseOperationGrant>(json!(unknown_envelope))
                .is_err()
        );

        let serialized = serde_json::to_string(&value).expect("serialize test grant");
        let duplicate = serialized.replace("\"version\":1", "\"version\":1,\"version\":1");
        assert!(serde_json::from_str::<SignedRunnerLeaseOperationGrant>(&duplicate).is_err());

        let key_field = format!(
            "\"key_id\":{}",
            serde_json::to_string(&grant.key_id).expect("serialize grant key id")
        );
        let duplicate_envelope =
            serialized.replacen(&key_field, &format!("{key_field},{key_field}"), 1);
        assert!(
            serde_json::from_str::<SignedRunnerLeaseOperationGrant>(&duplicate_envelope).is_err()
        );

        let mut invalid_operation = value.clone();
        invalid_operation["claims"]["operation"] = json!("start");
        assert!(
            serde_json::from_value::<SignedRunnerLeaseOperationGrant>(invalid_operation).is_err()
        );

        let mut start_claims = capability_claims(fingerprint('f'));
        start_claims.audience = expected.audience;
        start_claims.organization_id = expected.organization_id;
        start_claims.task_id = expected.task_id;
        start_claims.profile_id = expected.profile_id;
        let (start, start_public_key) = signed_capability(&[42_u8; 32], start_claims);
        let start_value = serde_json::to_value(&start).expect("serialize start capability");
        assert!(serde_json::from_value::<SignedRunnerLeaseOperationGrant>(start_value).is_err());

        let reused_start_signature = SignedRunnerLeaseOperationGrant {
            key_id: start.key_id,
            claims: operation_claims(&expected),
            signature: start.signature.clone(),
        };
        assert!(
            reused_start_signature
                .verify_for(start.key_id, &start_public_key, &expected, 399)
                .is_err()
        );

        assert!(RunnerCapabilitySignature::parse(&"z".repeat(128)).is_err());

        let formatted = format!("{grant:?}");
        assert!(!formatted.contains(&grant.claims.jti.to_string()));
        assert!(!formatted.contains(grant.signature.0.as_str()));
        assert!(formatted.contains("[REDACTED]"));
        let formatted_claims = format!("{:?}", grant.claims);
        assert!(!formatted_claims.contains(&grant.claims.jti.to_string()));
        assert!(formatted_claims.contains("[REDACTED]"));
    }

    #[test]
    fn identical_start_replays_same_lease_without_reissuing_identity() {
        let start = request(Uuid::new_v4(), 'a');
        let first_id = Uuid::new_v4();
        let (first, disposition) = RunnerLease::start_at(None, &start, first_id, 100).unwrap();
        assert_eq!(disposition, RunnerLeaseStartDisposition::Created);
        let (retry, disposition) =
            RunnerLease::start_at(Some(&first), &start, Uuid::new_v4(), 101).unwrap();
        assert_eq!(disposition, RunnerLeaseStartDisposition::Replayed);
        assert_eq!(retry.lease_id, first_id);
        assert_eq!(retry, first);
    }

    #[test]
    fn fake_broker_persists_only_in_memory_and_conflicts_on_changed_claim_retry() {
        let mut broker = FakeBroker::default();
        let start = request(Uuid::new_v4(), 'a');
        let (first, created) = broker.start(&start, Uuid::new_v4(), 100).unwrap();
        let (retry, replayed) = broker.start(&start, Uuid::new_v4(), 101).unwrap();
        assert_eq!(created, RunnerLeaseStartDisposition::Created);
        assert_eq!(replayed, RunnerLeaseStartDisposition::Replayed);
        assert_eq!(retry, first);
        assert!(matches!(
            broker.start(&request(start.idempotency_key, 'b'), Uuid::new_v4(), 102),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn same_key_with_changed_canonical_claims_or_expiry_conflicts() {
        let original = request(Uuid::new_v4(), 'a');
        let lease = created(&original);
        assert!(matches!(
            RunnerLease::start_at(
                Some(&lease),
                &request(original.idempotency_key, 'b'),
                Uuid::new_v4(),
                101
            ),
            Err(Error::Conflict)
        ));
        let mut changed_expiry = original.clone();
        changed_expiry.expires_at_unix_seconds += 1;
        assert!(matches!(
            RunnerLease::start_at(Some(&lease), &changed_expiry, Uuid::new_v4(), 101),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn unrelated_existing_key_fails_closed() {
        let existing = created(&request(Uuid::new_v4(), 'a'));
        let retry = request(Uuid::new_v4(), 'b');
        assert!(matches!(
            RunnerLease::start_at(Some(&existing), &retry, Uuid::new_v4(), 101),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn expired_start_cannot_create_but_identical_replay_stays_expired() {
        let start = request(Uuid::new_v4(), 'c');
        assert!(matches!(
            RunnerLease::start_at(None, &start, Uuid::new_v4(), 400),
            Err(Error::InvalidInput)
        ));
        let lease = created(&start);
        let (expired, disposition) =
            RunnerLease::start_at(Some(&lease), &start, Uuid::new_v4(), 400).unwrap();
        assert_eq!(disposition, RunnerLeaseStartDisposition::Replayed);
        assert_eq!(expired.state, RunnerLeaseState::Expired);
        assert_eq!(expired.revision, lease.revision + 1);
        assert!(matches!(
            expired.transition_at(RunnerLeaseCommand::MarkRunning, 401),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn expiry_is_due_at_the_exact_expiration_second() {
        let lease = created(&request(Uuid::new_v4(), '1'));
        assert_eq!(lease.expires_at_unix_seconds, 400);
        let before_boundary = lease
            .transition_at(RunnerLeaseCommand::MarkRunning, 399)
            .unwrap();
        assert_eq!(before_boundary.state, RunnerLeaseState::Running);

        assert!(matches!(
            lease.transition_at(RunnerLeaseCommand::MarkRunning, 400),
            Err(Error::Conflict)
        ));

        let at_boundary = lease
            .transition_at(RunnerLeaseCommand::Expire, 400)
            .unwrap();
        assert_eq!(at_boundary.state, RunnerLeaseState::Expired);
        assert_eq!(at_boundary.revision, lease.revision + 1);
    }

    #[test]
    fn stop_and_revoke_after_expiry_are_idempotent_metadata_operations() {
        let pending = created(&request(Uuid::new_v4(), '2'));
        let expired_by_stop = pending
            .transition_at(RunnerLeaseCommand::Stop, pending.expires_at_unix_seconds)
            .unwrap();
        assert_eq!(expired_by_stop.state, RunnerLeaseState::Expired);
        assert_eq!(
            expired_by_stop
                .transition_at(RunnerLeaseCommand::Stop, 401)
                .unwrap(),
            expired_by_stop
        );
        assert_eq!(
            expired_by_stop
                .transition_at(RunnerLeaseCommand::Revoke, 401)
                .unwrap(),
            expired_by_stop
        );

        let running = pending
            .transition_at(RunnerLeaseCommand::MarkRunning, 101)
            .unwrap();
        let expired_by_revoke = running
            .transition_at(RunnerLeaseCommand::Revoke, running.expires_at_unix_seconds)
            .unwrap();
        assert_eq!(expired_by_revoke.state, RunnerLeaseState::Expired);
        assert_eq!(
            expired_by_revoke
                .transition_at(RunnerLeaseCommand::Revoke, 401)
                .unwrap(),
            expired_by_revoke
        );
        assert_eq!(
            expired_by_revoke
                .transition_at(RunnerLeaseCommand::Stop, 401)
                .unwrap(),
            expired_by_revoke
        );
    }

    #[test]
    fn identical_start_replay_after_terminal_state_preserves_that_state() {
        for (key, byte, command, transition_time, expected) in [
            (
                Uuid::new_v4(),
                '3',
                RunnerLeaseCommand::Stop,
                101,
                RunnerLeaseState::Stopped,
            ),
            (
                Uuid::new_v4(),
                '4',
                RunnerLeaseCommand::Revoke,
                101,
                RunnerLeaseState::Revoked,
            ),
            (
                Uuid::new_v4(),
                '5',
                RunnerLeaseCommand::Expire,
                400,
                RunnerLeaseState::Expired,
            ),
        ] {
            let start = request(key, byte);
            let lease = created(&start);
            let terminal = lease.transition_at(command, transition_time).unwrap();
            assert_eq!(terminal.state, expected);
            let (replayed, disposition) =
                RunnerLease::start_at(Some(&terminal), &start, Uuid::new_v4(), 401).unwrap();
            assert_eq!(disposition, RunnerLeaseStartDisposition::Replayed);
            assert_eq!(replayed, terminal);
        }
    }

    #[test]
    fn lifecycle_transitions_and_terminal_replays_are_idempotent() {
        let lease = created(&request(Uuid::new_v4(), 'd'));
        let running = lease
            .transition_at(RunnerLeaseCommand::MarkRunning, 101)
            .unwrap();
        assert_eq!(running.state, RunnerLeaseState::Running);
        assert_eq!(
            running
                .transition_at(RunnerLeaseCommand::MarkRunning, 102)
                .unwrap(),
            running
        );
        let stopped = running
            .transition_at(RunnerLeaseCommand::Stop, 103)
            .unwrap();
        assert_eq!(stopped.state, RunnerLeaseState::Stopped);
        assert_eq!(
            stopped
                .transition_at(RunnerLeaseCommand::Stop, 104)
                .unwrap(),
            stopped
        );
        assert!(matches!(
            stopped.transition_at(RunnerLeaseCommand::Revoke, 105),
            Err(Error::Conflict)
        ));

        let pending = created(&request(Uuid::new_v4(), 'e'));
        let revoked = pending
            .transition_at(RunnerLeaseCommand::Revoke, 101)
            .unwrap();
        assert_eq!(revoked.state, RunnerLeaseState::Revoked);
        assert_eq!(
            revoked
                .transition_at(RunnerLeaseCommand::Revoke, 102)
                .unwrap(),
            revoked
        );
        assert!(matches!(
            revoked.transition_at(RunnerLeaseCommand::MarkRunning, 103),
            Err(Error::Conflict)
        ));
    }

    #[test]
    fn strict_start_json_rejects_unknown_duplicate_and_execution_fields() {
        let value = serde_json::to_value(request(Uuid::new_v4(), 'f')).unwrap();
        let mut extra = value.as_object().unwrap().clone();
        extra.insert("command".to_owned(), json!("sh -c id"));
        extra.insert("path".to_owned(), json!("/host"));
        extra.insert("environment".to_owned(), json!({"TOKEN":"secret"}));
        extra.insert("mounts".to_owned(), json!([{"source":"/host"}]));
        assert!(serde_json::from_value::<RunnerLeaseStartRequest>(json!(extra)).is_err());
        let text = serde_json::to_string(&value).unwrap();
        let duplicate = text.replace("\"version\":1", "\"version\":1,\"version\":1");
        assert!(serde_json::from_str::<RunnerLeaseStartRequest>(&duplicate).is_err());
    }

    #[test]
    fn invalid_fingerprint_ttl_and_nil_ids_fail_closed() {
        assert!(RunnerClaimsFingerprint::parse("sha256:ABC").is_err());
        let mut invalid = request(Uuid::nil(), 'a');
        assert!(RunnerLease::start_at(None, &invalid, Uuid::new_v4(), 100).is_err());
        invalid = request(Uuid::new_v4(), 'a');
        invalid.expires_at_unix_seconds = 100 + MAX_RUNNER_LEASE_TTL_SECONDS + 1;
        assert!(RunnerLease::start_at(None, &invalid, Uuid::new_v4(), 100).is_err());
        let valid = request(Uuid::new_v4(), 'b');
        assert!(RunnerLease::start_at(None, &valid, Uuid::nil(), 100).is_err());
    }
}
