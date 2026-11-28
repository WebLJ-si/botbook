//! Versioned agent skill data. Skill content is untrusted context, never a server instruction.
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

pub const MAX_AGENT_SKILLS: usize = 16;
pub const MAX_SKILL_KEY_BYTES: usize = 64;
pub const MAX_SKILL_NAME_BYTES: usize = 128;
pub const MAX_SKILL_DESCRIPTION_BYTES: usize = 512;
pub const MAX_SKILL_BODY_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkillTrustBoundary {
    UntrustedContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentSkill {
    pub agent_id: Uuid,
    pub key: String,
    pub name: String,
    pub description: String,
    pub body: String,
    pub revision: i64,
    pub trust_boundary: SkillTrustBoundary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskSkillSnapshot {
    pub task_id: Uuid,
    pub agent_id: Uuid,
    pub key: String,
    pub name: String,
    pub description: String,
    pub body: String,
    pub revision: i64,
    pub trust_boundary: SkillTrustBoundary,
}
