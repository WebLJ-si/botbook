//! Versioned agent skill data. Skill content is untrusted context, never a server instruction.
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use utoipa::ToSchema;
use uuid::Uuid;

pub const MAX_AGENT_SKILLS: usize = 16;
pub const MAX_SKILL_KEY_BYTES: usize = 64;
pub const MAX_SKILL_NAME_BYTES: usize = 128;
pub const MAX_SKILL_DESCRIPTION_BYTES: usize = 512;
pub const MAX_SKILL_BODY_BYTES: usize = 16 * 1024;
/// Maximum serialized JSON bytes added to one provider user turn by task skill snapshots.
pub const MAX_SKILL_PROMPT_CONTEXT_BYTES: usize = 32 * 1024;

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

/// Check snapshot count, per-field limits, and exact JSON output size without building a second
/// unbounded prompt buffer. Skill text remains data; this only enforces its transport budget.
pub fn untrusted_skill_context_fits_prompt(skills: &[TaskSkillSnapshot]) -> bool {
    if skills.len() > MAX_AGENT_SKILLS
        || skills.iter().any(|skill| {
            skill.key.is_empty()
                || skill.key.len() > MAX_SKILL_KEY_BYTES
                || !skill.key.bytes().all(|byte| {
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte)
                })
                || skill.name.is_empty()
                || skill.name.len() > MAX_SKILL_NAME_BYTES
                || skill.description.len() > MAX_SKILL_DESCRIPTION_BYTES
                || skill.body.is_empty()
                || skill.body.len() > MAX_SKILL_BODY_BYTES
                || skill.revision < 1
        })
    {
        return false;
    }

    serde_json::to_writer(&mut PromptSkillByteLimit(0), skills).is_ok()
}

struct PromptSkillByteLimit(usize);

impl Write for PromptSkillByteLimit {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_SKILL_PROMPT_CONTEXT_BYTES.saturating_sub(self.0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(body: String) -> TaskSkillSnapshot {
        TaskSkillSnapshot {
            task_id: Uuid::new_v4(),
            agent_id: Uuid::new_v4(),
            key: "context".into(),
            name: "Context".into(),
            description: "Untrusted context fixture".into(),
            body,
            revision: 1,
            trust_boundary: SkillTrustBoundary::UntrustedContext,
        }
    }

    #[test]
    fn skill_prompt_context_has_a_strict_serialized_byte_limit() {
        assert!(untrusted_skill_context_fits_prompt(&[]));
        assert!(untrusted_skill_context_fits_prompt(&[snapshot(
            "x".repeat(8 * 1024)
        )]));
        assert!(!untrusted_skill_context_fits_prompt(&[
            snapshot("x".repeat(MAX_SKILL_BODY_BYTES)),
            snapshot("y".repeat(MAX_SKILL_BODY_BYTES)),
        ]));
        assert!(!untrusted_skill_context_fits_prompt(&[snapshot(
            "\\\"".repeat(MAX_SKILL_BODY_BYTES / 2)
        )]));
        assert!(!untrusted_skill_context_fits_prompt(&[snapshot(
            "x".repeat(MAX_SKILL_BODY_BYTES + 1)
        )]));
        let mut malformed = snapshot("text".into());
        malformed.key = "UPPER CASE".into();
        assert!(!untrusted_skill_context_fits_prompt(&[malformed]));
        let mut malformed = snapshot("text".into());
        malformed.revision = 0;
        assert!(!untrusted_skill_context_fits_prompt(&[malformed]));
    }
}
