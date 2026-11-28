//! Non-executable, default-deny policy contract for a future Composio adapter.
//!
//! These values do not call Composio or establish that an external account is
//! connected. Runtime code must derive task provenance from the live store for
//! every invocation and must never accept authority fields from model output.
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

const MAX_QUERY_BYTES: usize = 256;
const MAX_RECORD_ID_BYTES: usize = 128;
const MAX_RECIPIENT_BYTES: usize = 320;
const MAX_SUBJECT_BYTES: usize = 256;
const MAX_DRAFT_BYTES: usize = 8 * 1024;
const MAX_ACTIONS_PER_CONSENT: usize = 16;

/// This initial fixed catalog is illustrative and is not bound to a toolkit.
/// It deliberately contains no send/delete/payment operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComposioActionId {
    SearchRecords,
    ReadRecord,
    CreateDraft,
}

/// Strict bounded arguments for the fixed, non-executable action contract.
/// Do not derive `Debug`: argument text must not leak through diagnostics.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComposioActionArguments {
    SearchRecords {
        query: String,
        limit: u8,
    },
    ReadRecord {
        record_id: String,
    },
    CreateDraft {
        recipient: String,
        subject: String,
        body: String,
    },
}

impl ComposioActionArguments {
    pub fn action_id(&self) -> ComposioActionId {
        match self {
            Self::SearchRecords { .. } => ComposioActionId::SearchRecords,
            Self::ReadRecord { .. } => ComposioActionId::ReadRecord,
            Self::CreateDraft { .. } => ComposioActionId::CreateDraft,
        }
    }

    /// Validates byte limits and rejects control characters before any future
    /// adapter can serialize these values. This function performs no I/O.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::SearchRecords { query, limit } => {
                bounded_text(query, MAX_QUERY_BYTES) && (1..=20).contains(limit)
            }
            Self::ReadRecord { record_id } => bounded_text(record_id, MAX_RECORD_ID_BYTES),
            Self::CreateDraft {
                recipient,
                subject,
                body,
            } => {
                bounded_text(recipient, MAX_RECIPIENT_BYTES)
                    && bounded_text(subject, MAX_SUBJECT_BYTES)
                    && bounded_text(body, MAX_DRAFT_BYTES)
            }
        }
    }
}

fn bounded_text(value: &str, max_bytes: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control)
}

/// Admin-consent record. A future API must set `granted_by` only after its
/// authenticated owner/admin role check; this DTO alone is not that check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ComposioActionConsent {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub agent_id: Uuid,
    pub policy_revision: u64,
    pub granted_by: Uuid,
    pub granted_at: i64,
    pub expires_at: i64,
    pub allowed_actions: Vec<ComposioActionId>,
}

/// Missing consent or a disabled policy always denies. Policy is agent- and
/// organization-scoped; a revision change invalidates stale consent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ComposioActionPolicy {
    pub organization_id: Uuid,
    pub agent_id: Uuid,
    pub revision: u64,
    pub enabled: bool,
    pub consent: Option<ComposioActionConsent>,
}

impl ComposioActionPolicy {
    pub fn disabled(organization_id: Uuid, agent_id: Uuid) -> Self {
        Self {
            organization_id,
            agent_id,
            revision: 0,
            enabled: false,
            consent: None,
        }
    }
}

/// Trusted metadata loaded from the current task/provenance rows for each call.
/// It must not be deserialized from a model tool request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComposioTaskProvenance {
    pub organization_id: Uuid,
    pub task_id: Uuid,
    pub agent_id: Uuid,
    pub state: ComposioTaskState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposioTaskState {
    Running,
    Queued,
    Suspended,
    Terminal,
}

/// Safe audit projection: identifiers and policy version only, never arguments,
/// prompt/output content, provider credentials, or external response bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ComposioActionAudit {
    pub organization_id: Uuid,
    pub task_id: Uuid,
    pub agent_id: Uuid,
    pub consent_id: Uuid,
    pub action: ComposioActionId,
    pub policy_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposioActionDecision {
    Denied,
    Allowed(ComposioActionAudit),
}

/// Pure policy check. A production call site must freshly construct
/// `ComposioTaskProvenance` from the organization-local store on every action.
pub fn authorize_composio_action(
    policy: &ComposioActionPolicy,
    task: ComposioTaskProvenance,
    arguments: &ComposioActionArguments,
    now: i64,
) -> ComposioActionDecision {
    let Some(consent) = policy.consent.as_ref() else {
        return ComposioActionDecision::Denied;
    };
    let action = arguments.action_id();
    if !policy.enabled
        || !arguments.is_valid()
        || policy.organization_id.is_nil()
        || policy.agent_id.is_nil()
        || policy.revision == 0
        || consent.id.is_nil()
        || consent.policy_revision != policy.revision
        || consent.organization_id != policy.organization_id
        || consent.agent_id != policy.agent_id
        || consent.granted_by.is_nil()
        || consent.granted_at < 0
        || consent.granted_at > now
        || consent.expires_at <= now
        || consent.allowed_actions.is_empty()
        || consent.allowed_actions.len() > MAX_ACTIONS_PER_CONSENT
        || consent
            .allowed_actions
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            != consent.allowed_actions.len()
        || !consent.allowed_actions.contains(&action)
        || task.organization_id != policy.organization_id
        || task.task_id.is_nil()
        || task.agent_id != policy.agent_id
        || task.state != ComposioTaskState::Running
    {
        return ComposioActionDecision::Denied;
    }
    ComposioActionDecision::Allowed(ComposioActionAudit {
        organization_id: task.organization_id,
        task_id: task.task_id,
        agent_id: task.agent_id,
        consent_id: consent.id,
        action,
        policy_revision: policy.revision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (Uuid, Uuid, Uuid, Uuid) {
        (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        )
    }

    fn enabled_policy(org: Uuid, agent: Uuid) -> ComposioActionPolicy {
        ComposioActionPolicy {
            organization_id: org,
            agent_id: agent,
            revision: 7,
            enabled: true,
            consent: Some(ComposioActionConsent {
                id: Uuid::new_v4(),
                organization_id: org,
                agent_id: agent,
                policy_revision: 7,
                granted_by: Uuid::new_v4(),
                granted_at: 10,
                expires_at: 100,
                allowed_actions: vec![ComposioActionId::SearchRecords],
            }),
        }
    }

    fn running_task(org: Uuid, agent: Uuid, task: Uuid) -> ComposioTaskProvenance {
        ComposioTaskProvenance {
            organization_id: org,
            task_id: task,
            agent_id: agent,
            state: ComposioTaskState::Running,
        }
    }

    #[test]
    fn composio_policy_defaults_to_deny_without_consent() {
        let (org, agent, task, _) = ids();
        let decision = authorize_composio_action(
            &ComposioActionPolicy::disabled(org, agent),
            running_task(org, agent, task),
            &ComposioActionArguments::SearchRecords {
                query: "invoice".into(),
                limit: 5,
            },
            20,
        );
        assert_eq!(decision, ComposioActionDecision::Denied);
    }

    #[test]
    fn composio_policy_requires_current_admin_consent_revision_and_action() {
        let (org, agent, task, _) = ids();
        let mut policy = enabled_policy(org, agent);
        assert!(matches!(
            authorize_composio_action(
                &policy,
                running_task(org, agent, task),
                &ComposioActionArguments::SearchRecords {
                    query: "invoice".into(),
                    limit: 5,
                },
                20,
            ),
            ComposioActionDecision::Allowed(_)
        ));
        policy.revision += 1;
        assert_eq!(
            authorize_composio_action(
                &policy,
                running_task(org, agent, task),
                &ComposioActionArguments::SearchRecords {
                    query: "invoice".into(),
                    limit: 5,
                },
                20,
            ),
            ComposioActionDecision::Denied
        );
        policy.revision -= 1;
        assert_eq!(
            authorize_composio_action(
                &policy,
                running_task(org, agent, task),
                &ComposioActionArguments::ReadRecord {
                    record_id: "r-1".into(),
                },
                20,
            ),
            ComposioActionDecision::Denied
        );
        policy.enabled = false;
        assert_eq!(
            authorize_composio_action(
                &policy,
                running_task(org, agent, task),
                &ComposioActionArguments::SearchRecords {
                    query: "invoice".into(),
                    limit: 5,
                },
                20,
            ),
            ComposioActionDecision::Denied
        );
        assert_eq!(
            authorize_composio_action(
                &policy,
                running_task(org, agent, task),
                &ComposioActionArguments::ReadRecord {
                    record_id: "r-1".into(),
                },
                20,
            ),
            ComposioActionDecision::Denied
        );
    }

    #[test]
    fn composio_policy_revalidates_live_task_scope_state_and_expiry() {
        let (org, agent, task, other) = ids();
        let policy = enabled_policy(org, agent);
        let action = ComposioActionArguments::SearchRecords {
            query: "invoice".into(),
            limit: 5,
        };
        for provenance in [
            running_task(other, agent, task),
            running_task(org, other, task),
            ComposioTaskProvenance {
                state: ComposioTaskState::Suspended,
                ..running_task(org, agent, task)
            },
        ] {
            assert_eq!(
                authorize_composio_action(&policy, provenance, &action, 20),
                ComposioActionDecision::Denied
            );
        }
        assert_eq!(
            authorize_composio_action(&policy, running_task(org, agent, task), &action, 100),
            ComposioActionDecision::Denied
        );
    }

    #[test]
    fn composio_policy_arguments_are_fixed_bounded_and_reject_unknown_fields() {
        let valid: ComposioActionArguments =
            serde_json::from_str(r#"{"operation":"search_records","query":"invoice","limit":5}"#)
                .unwrap();
        assert!(valid.is_valid());
        assert!(
            serde_json::from_str::<ComposioActionArguments>(
                r#"{"operation":"search_records","query":"invoice","limit":5,"org_id":"caller"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<ComposioActionArguments>(
                r#"{"operation":"delete_everything","id":"1"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<ComposioActionArguments>(
                r#"{"operation":"read_record","record_id":"r-1","organization_id":"caller"}"#
            )
            .is_err()
        );
        assert!(
            !ComposioActionArguments::SearchRecords {
                query: "x".repeat(MAX_QUERY_BYTES + 1),
                limit: 1,
            }
            .is_valid()
        );
        assert!(
            !ComposioActionArguments::SearchRecords {
                query: "invoice".into(),
                limit: 0,
            }
            .is_valid()
        );
        assert!(
            ComposioActionArguments::CreateDraft {
                recipient: "person@example.test".into(),
                subject: "Status".into(),
                body: "Draft only".into(),
            }
            .is_valid()
        );
        assert!(
            !ComposioActionArguments::CreateDraft {
                recipient: "person@example.test".into(),
                subject: "Status".into(),
                body: "x".repeat(MAX_DRAFT_BYTES + 1),
            }
            .is_valid()
        );
    }

    #[test]
    fn composio_policy_audit_contains_identifiers_only() {
        let (org, agent, task, _) = ids();
        let policy = enabled_policy(org, agent);
        let action = ComposioActionArguments::SearchRecords {
            query: "PRIVATE-SENTINEL-QUERY".into(),
            limit: 5,
        };
        let ComposioActionDecision::Allowed(audit) =
            authorize_composio_action(&policy, running_task(org, agent, task), &action, 20)
        else {
            panic!("valid consent and task scope should authorize the fixed contract")
        };
        let encoded = serde_json::to_string(&audit).unwrap();
        assert!(!encoded.contains("PRIVATE-SENTINEL-QUERY"));
        assert_eq!(audit.organization_id, org);
        assert_eq!(audit.task_id, task);
        assert_eq!(audit.agent_id, agent);
        assert_eq!(audit.policy_revision, 7);
    }
}
