//! Bounded chat questions and one-time answers. Text is untrusted display data.
use crate::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChatQuestionKind {
    Boolean,
    Choice,
}

/// Input definition for a bounded room question. All strings remain untrusted display data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChatQuestionSpec {
    pub prompt: String,
    pub kind: ChatQuestionKind,
    #[serde(default)]
    pub choices: Vec<String>,
    pub ttl_seconds: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChatQuestionStatus {
    Open,
    Answered,
    Expired,
}

/// Answers are constrained to server-created buttons; choice text is never accepted back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChatQuestionAnswer {
    Boolean { value: bool },
    Choice { index: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChatQuestion {
    pub id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub message_sequence: i64,
    pub prompt: String,
    pub kind: ChatQuestionKind,
    /// Boolean buttons use client-localized labels; choice labels are immutable server data.
    pub choices: Vec<String>,
    pub status: ChatQuestionStatus,
    pub answer: Option<ChatQuestionAnswer>,
    pub answered_by: Option<Uuid>,
    pub created_by: Uuid,
    pub created_at: i64,
    pub expires_at: i64,
    pub answered_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChatQuestionPage {
    /// Chronological order; use next_before to request older questions.
    pub questions: Vec<ChatQuestion>,
    pub next_before: Option<i64>,
}
