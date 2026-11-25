//! Response-style suggestions only; these values never grant execution authority.
use crate::{ContextTrust, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerLanguage {
    #[default]
    Auto,
    Sl,
    En,
}
impl AnswerLanguage {
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Sl => "sl",
            Self::En => "en",
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResponseDetail {
    #[default]
    Auto,
    Brief,
    Balanced,
    Detailed,
}
impl ResponseDetail {
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Brief => "brief",
            Self::Balanced => "balanced",
            Self::Detailed => "detailed",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UserPreferences {
    pub user_id: Uuid,
    pub preferred_language: AnswerLanguage,
    pub response_detail: ResponseDetail,
    pub revision: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserPreferenceContext {
    pub trust: ContextTrust,
    pub preferred_language: AnswerLanguage,
    pub response_detail: ResponseDetail,
    pub revision: i64,
}
