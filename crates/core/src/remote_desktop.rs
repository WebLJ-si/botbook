//! Metadata and authorization state for optional remote-desktop sessions.
//!
//! These records do not establish a node connection, prove node identity, or
//! start/close a screen transport. The opaque node identifier is not mTLS proof.

use crate::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemoteDesktopNodeState {
    Approved,
    Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemoteDesktopSessionState {
    Pending,
    Approved,
    Revoked,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RemoteDesktopNode {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub label: String,
    pub state: RemoteDesktopNodeState,
    pub approved_by: Uuid,
    pub approved_at: i64,
    pub revoked_by: Option<Uuid>,
    pub revoked_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RemoteDesktopControlGrant {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub session_id: Uuid,
    pub task_id: Uuid,
    pub granted_by: Uuid,
    pub granted_at: i64,
    pub expires_at: i64,
    pub revoked_by: Option<Uuid>,
    pub revoked_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RemoteDesktopSession {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub task_id: Uuid,
    pub node_id: Uuid,
    pub requester_user_id: Uuid,
    pub state: RemoteDesktopSessionState,
    pub requested_at: i64,
    pub expires_at: i64,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<i64>,
    pub revoked_by: Option<Uuid>,
    pub revoked_at: Option<i64>,
    pub control_grant: Option<RemoteDesktopControlGrant>,
    /// Metadata authorization only; no node handshake or active screen stream is implied.
    pub view_allowed: bool,
    pub input_allowed: bool,
}
