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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        self.claims.validate_for(
            expected_audience,
            expected_request_fingerprint,
            now_unix_seconds,
        )?;
        if expected_key_id.is_nil() || self.key_id != expected_key_id {
            return Err(Error::Unauthorized);
        }

        let message = capability_message(self.key_id, &self.claims)?;

        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pinned_public_key)
            .verify(&message, &self.signature.decode()?)
            .map_err(|_| Error::Unauthorized)?;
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
            return self.with_state(RunnerLeaseState::Expired);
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
                if now_unix_seconds < self.expires_at_unix_seconds {
                    return Err(Error::Conflict);
                }
                RunnerLeaseState::Expired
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

        let at_boundary = lease
            .transition_at(RunnerLeaseCommand::MarkRunning, 400)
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
