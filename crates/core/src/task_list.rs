//! Queue/history discovery returns metadata, not bulk conversation content.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStateFilter {
    AwaitingApproval,
    WaitingBus,
    WaitingQuestion,
    Queued,
    Running,
    Completed,
    Failed,
}
impl TaskStateFilter {
    pub fn key(self) -> &'static str {
        match self {
            Self::AwaitingApproval => "awaiting_approval",
            Self::WaitingBus => "waiting_bus",
            Self::WaitingQuestion => "waiting_question",
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskSummary {
    pub id: Uuid,
    pub state: String,
    pub shared: bool,
    pub execution_kind: String,
    pub error: Option<String>,
    pub agent_id: Uuid,
    pub profile_id: Uuid,
    pub session_id: Option<Uuid>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskPage {
    pub tasks: Vec<TaskSummary>,
    pub next_before: Option<i64>,
}
