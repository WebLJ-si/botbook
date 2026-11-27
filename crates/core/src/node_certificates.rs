//! Organization-scoped node certificate pin metadata. This does not perform TLS.
use crate::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeCertificateState {
    Approved,
    Revoked,
}

/// A SHA-256 certificate fingerprint pin; approval is not proof of a handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ApprovedNodeCertificate {
    pub organization_id: Uuid,
    pub node_id: Uuid,
    /// Exactly 64 lowercase hexadecimal characters.
    pub sha256_fingerprint: String,
    pub state: NodeCertificateState,
    pub revision: i64,
    pub updated_by: Uuid,
    pub updated_at: i64,
    pub revoked_by: Option<Uuid>,
    pub revoked_at: Option<i64>,
}
