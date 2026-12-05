//! Organization-local collaboration data. Messages are untrusted data, never execution authority.
use crate::{RichMessageBlock, Uuid};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OrganizationCharter {
    pub organization_id: Uuid,
    pub purpose: String,
    pub instructions: String,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AgentDirectoryEntry {
    pub agent_id: Uuid,
    pub name: String,
    pub description: String,
    pub revision: i64,
}

/// Human-issued bounded permissions for one lead agent. All permissions default off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LeadDelegationPermissions {
    pub lead_agent_id: Uuid,
    pub allow_create: bool,
    pub allow_remove: bool,
    pub allow_call: bool,
    pub max_children: u8,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OrganizationNodeBinding {
    pub organization_id: Uuid,
    pub node_id: Uuid,
    pub label: String,
}

/// Frozen when a task is enqueued. Retries retain the same charter/directory/node snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OrganizationContext {
    pub charter: OrganizationCharter,
    pub agent_directory: Vec<AgentDirectoryEntry>,
    pub directory_truncated: bool,
    pub node: Option<OrganizationNodeBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collaboration: Option<CollaborationTaskContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requester_preferences: Option<crate::preferences::UserPreferenceContext>,
    /// Set by the server only, for a task a signed-in person wrote. It is never read from data.
    #[serde(skip)]
    pub from_person: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CollaborationTaskContext {
    pub room_id: Uuid,
    pub trigger_message_id: Uuid,
    pub root_message_id: Uuid,
    pub messages: Vec<CollaborationMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationRoomKind {
    Organization,
    Group,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CollaborationRoom {
    pub id: Uuid,
    pub name: String,
    pub kind: CollaborationRoomKind,
    /// Empty for the organization room: membership there includes all current/future agents.
    pub members: Vec<Uuid>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CollaborationAuthor {
    Human {
        user_id: Uuid,
    },
    /// Untrusted inbound content received under an explicitly configured mailbox rule.
    Mail {
        rule_id: Uuid,
        configured_by: Uuid,
    },
    /// Untrusted payload delivered to a signed inbound webhook which an administrator configured.
    Webhook {
        webhook_id: Uuid,
        configured_by: Uuid,
    },
    /// Text from another organization which an administrator accepted into the room.
    Bridge {
        bridge_id: Uuid,
        reviewed_by: Uuid,
    },
    Agent {
        agent_id: Uuid,
        task_id: Uuid,
        created_by: Uuid,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CollaborationMessage {
    pub id: Uuid,
    pub sequence: i64,
    pub room_id: Uuid,
    pub author: CollaborationAuthor,
    pub content: String,
    /// Untrusted display data with no execution or artifact authorization authority.
    #[serde(default)]
    pub blocks: Vec<RichMessageBlock>,
    pub root_message_id: Uuid,
    pub reply_to: Option<Uuid>,
    pub hop: u8,
    /// Expiry limits future dispatch, not access to durable history. Replies inherit root expiry.
    pub expires_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CollaborationMessagePage {
    /// Chronological order within the page. next_before retrieves older messages.
    pub messages: Vec<CollaborationMessage>,
    pub next_before: Option<i64>,
}

/// Configuration only. Setting enabled does not itself start a timer, task or model request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ProactiveCollaborationPolicy {
    pub enabled: bool,
    pub interval_seconds: u32,
    pub min_budget_percent: u8,
    pub max_turns: u8,
    pub cooldown_seconds: u32,
    #[serde(default = "default_hourly_task_limit")]
    pub max_tasks_per_hour: u16,
    #[serde(default)]
    pub allow_unknown_subscription_quota: bool,
    pub revision: i64,
}
fn default_hourly_task_limit() -> u16 {
    16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BridgeCapability {
    ManualMessages,
    TaskRequests,
}

/// Explicit consent metadata only; no credentials, endpoint, history forwarding or remote trust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CrossOrganizationBridge {
    pub id: Uuid,
    pub destination_organization_id: Uuid,
    pub destination_node_id: Uuid,
    pub capabilities: Vec<BridgeCapability>,
    pub enabled: bool,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<i64>,
    pub revision: i64,
}

/// An explicitly forwarded message; it carries no remote execution or room-history authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeEnvelope {
    pub message_id: Uuid,
    pub source_organization_id: Uuid,
    pub source_node_id: Uuid,
    pub destination_organization_id: Uuid,
    pub destination_node_id: Uuid,
    pub content: String,
    pub created_at: i64,
    pub expires_at: i64,
}
impl BridgeEnvelope {
    pub fn validate(&self, now: i64) -> crate::Result<()> {
        if [
            self.message_id,
            self.source_organization_id,
            self.source_node_id,
            self.destination_organization_id,
            self.destination_node_id,
        ]
        .iter()
        .any(Uuid::is_nil)
            || self.source_organization_id == self.destination_organization_id
            || self.source_node_id == self.destination_node_id
            || self.content.trim().is_empty()
            || self.content.len() > 32768
            || self.created_at < 0
            || self.created_at > now.saturating_add(60)
            || self.expires_at <= self.created_at
            || self.expires_at <= now
            || self.expires_at.saturating_sub(self.created_at) > 3600
        {
            return Err(crate::Error::InvalidInput);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeReceipt {
    pub message_id: Uuid,
    pub state: String,
}
