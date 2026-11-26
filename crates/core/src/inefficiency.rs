//! Bounded, observe-only task inefficiency signals. Reports contain metadata only.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InefficiencySignalKind {
    RepeatedInput,
    RepeatedFailure,
    NearIdenticalMessage,
    PingPong,
    PoorUsageToProgress,
    NoProgress,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InefficiencySignal {
    pub kind: InefficiencySignalKind,
    pub count: u32,
    pub task_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InefficiencyReport {
    pub window_start: i64,
    pub window_end: i64,
    pub sampled_tasks: u32,
    pub sample_truncated: bool,
    pub oversized_inputs_skipped: u32,
    pub oversized_messages_skipped: u32,
    pub signals: Vec<InefficiencySignal>,
}
