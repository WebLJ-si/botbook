//! Bounded, observe-only task inefficiency signals. Reports contain metadata only.
use crate::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InefficiencySignalKind {
    RepeatedInput,
    NearDuplicateInput,
    PingPong,
    NoProgress,
    RepeatedFailure,
}

/// Content-free machine-readable basis explaining why a signal was emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InefficiencySignalBasis {
    RepeatedInputFingerprint,
    NearDuplicateWordBigrams,
    ReciprocalCompletedBusCalls,
    RepeatedRunsWithoutStructuredOutcome,
    RepeatedFailureKey,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InefficiencySignal {
    pub kind: InefficiencySignalKind,
    pub basis: InefficiencySignalBasis,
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
    pub sampled_completed_bus_requests: u32,
    pub completed_bus_request_sample_truncated: bool,
    pub signals: Vec<InefficiencySignal>,
    /// Descriptive provider-usage and observable-outcome coverage; never an efficiency judgment.
    pub usage_outcomes: UsageOutcomeReport,
}

/// Aggregate, content-free usage coverage for sampled completed tasks.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UsageOutcomeReport {
    pub sampled_recent_tasks: u32,
    pub sampled_completed_tasks: u32,
    pub completed_tasks_without_agent: u32,
    pub task_sample_truncated: bool,
    pub attempt_rows_examined: u32,
    pub tasks_with_complete_provider_usage: u32,
    pub tasks_with_incomplete_provider_usage: u32,
    pub tasks_over_attempt_cap: u32,
    pub tasks_with_structured_result: u32,
    pub tasks_with_artifact_transfer: u32,
    pub tasks_with_any_outcome_proxy: u32,
    pub measured_tasks_with_outcome_proxy: u32,
    pub provider_reported_input_tokens: u64,
    pub provider_reported_output_tokens: u64,
    pub input_tokens_for_outcome_proxy_tasks: u64,
    pub output_tokens_for_outcome_proxy_tasks: u64,
    pub sampled_agent_groups: u32,
    pub agents_truncated: bool,
    pub agents: Vec<AgentUsageOutcome>,
}

/// A descriptive per-agent aggregate. It does not label quality or request an action.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AgentUsageOutcome {
    pub agent_id: Uuid,
    pub sampled_completed_tasks: u32,
    pub tasks_with_complete_provider_usage: u32,
    pub tasks_with_incomplete_provider_usage: u32,
    pub tasks_over_attempt_cap: u32,
    pub tasks_with_structured_result: u32,
    pub tasks_with_artifact_transfer: u32,
    pub tasks_with_any_outcome_proxy: u32,
    pub measured_tasks_with_outcome_proxy: u32,
    pub provider_reported_input_tokens: u64,
    pub provider_reported_output_tokens: u64,
    pub input_tokens_for_outcome_proxy_tasks: u64,
    pub output_tokens_for_outcome_proxy_tasks: u64,
}
