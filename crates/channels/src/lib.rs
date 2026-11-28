//! Optional channels. Decoding content confers no authority; sender/session policy is explicit.
use botbook_core::{ContextTrust, Result};
use serde::{Deserialize, Serialize};

pub mod discord_rich;
pub mod organization_bridge;
pub mod slack_rich;
pub mod telegram;
pub mod telegram_rich;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncomingMessage {
    pub update_id: i64,
    pub message_id: i64,
    pub chat_id: i64,
    pub sender_id: u64,
    pub text: String,
    pub trust: ContextTrust,
}
pub trait Channel {
    fn name(&self) -> &'static str;
    fn enabled(&self) -> bool;
    fn decode(&self, payload: &[u8]) -> Result<Option<IncomingMessage>>;
}
pub mod diagnostics;
