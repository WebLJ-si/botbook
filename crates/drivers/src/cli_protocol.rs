//! Bounded, single-turn CLI stdout decoding. This module never starts a process or grants tools.
use botbook_core::{DriverKind, Error, Result, Uuid};
use serde_json::Value;

const MAX_LINE: usize = 128 * 1024;
const MAX_TRANSCRIPT: usize = 1024 * 1024;
const MAX_ANSWER: usize = 32 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Initial,
    Ready,
    Active,
    Complete,
    Failed,
}

/// The web searches and opened addresses one CLI event reports, bounded, for the activity log.
pub fn web_calls(event: &Value) -> Vec<String> {
    let line = |tool: &str, value: Option<&Value>| {
        let text: String = value
            .and_then(Value::as_str)?
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        (!text.is_empty()).then(|| format!("{tool}: {text}"))
    };
    match event.get("type").and_then(Value::as_str) {
        // Claude Code stream-json.
        Some("assistant") => event
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(20)
            .filter_map(|item| match item.get("name").and_then(Value::as_str)? {
                "WebSearch" => line("WebSearch", item.pointer("/input/query")),
                "WebFetch" => line("WebFetch", item.pointer("/input/url")),
                _ => None,
            })
            .collect(),
        // Codex `--json`.
        Some("item.completed")
            if event.pointer("/item/type").and_then(Value::as_str) == Some("web_search") =>
        {
            line("WebFetch", event.pointer("/item/action/url"))
                .or_else(|| line("WebSearch", event.pointer("/item/query")))
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Counts explicitly reported by Codex, not quota availability or a billing estimate.
pub use botbook_core::usage::TokenUsage;

/// Intentionally does not implement Debug: never accidentally log CLI answer content.
pub struct CliResult {
    pub answer: String,
    pub session_id: Uuid,
    pub usage: Option<TokenUsage>,
}

/// Feed one complete JSON line at a time. A failed decoder cannot recover by seeing later success.
/// The future process supervisor must also bound reads *before* allocating a complete line.
pub struct Decoder {
    kind: DriverKind,
    state: State,
    bytes: usize,
    session: Option<Uuid>,
    answer: Option<String>,
    usage: Option<TokenUsage>,
}

fn unavailable(_: impl std::fmt::Debug) -> Error {
    Error::DriverUnavailable
}
fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or(Error::DriverUnavailable)
}
/// Claude reports cache reads and writes outside `input_tokens`; ours counts them in the total.
/// Missing or unrepresentable fields give no usage rather than a guessed count.
fn claude_usage(usage: &Value) -> Option<TokenUsage> {
    let optional = |key: &str| usage.get(key).map_or(Some(0), Value::as_u64);
    let cached_input = optional("cache_read_input_tokens")?;
    let input = usage
        .get("input_tokens")?
        .as_u64()?
        .checked_add(optional("cache_creation_input_tokens")?)?
        .checked_add(cached_input)?;
    let output = usage.get("output_tokens")?.as_u64()?;
    (input <= i64::MAX as u64 && output <= i64::MAX as u64).then_some(TokenUsage {
        input,
        cached_input,
        output,
    })
}
fn answer(value: &str) -> Result<String> {
    if value.trim().is_empty() || value.len() > MAX_ANSWER {
        return Err(Error::DriverUnavailable);
    }
    Ok(value.to_owned())
}

impl Decoder {
    pub fn new(kind: DriverKind) -> Result<Self> {
        if matches!(
            kind,
            DriverKind::Mock | DriverKind::OpenAiEndpoint | DriverKind::Acp
        ) {
            return Err(Error::InvalidInput);
        }
        Ok(Self {
            kind,
            state: State::Initial,
            bytes: 0,
            session: None,
            answer: None,
            usage: None,
        })
    }
    pub fn push_line(&mut self, line: &str) -> Result<()> {
        let outcome = self.accept(line);
        if outcome.is_err() {
            // Do not preserve a partially successful result after malformed/failing output.
            self.state = State::Failed;
            self.answer = None;
            self.usage = None;
        }
        outcome
    }
    fn accept(&mut self, line: &str) -> Result<()> {
        if matches!(self.state, State::Failed | State::Complete) || line.len() > MAX_LINE {
            return Err(Error::DriverUnavailable);
        }
        self.bytes = self
            .bytes
            .checked_add(line.len() + 1)
            .ok_or(Error::DriverUnavailable)?;
        if self.bytes > MAX_TRANSCRIPT {
            return Err(Error::DriverUnavailable);
        }
        let event: Value = serde_json::from_str(line).map_err(unavailable)?;
        let event_type = text(&event, "type")?;
        match self.kind {
            DriverKind::ClaudeCli => self.claude(&event, event_type),
            DriverKind::CodexCli => self.codex(&event, event_type),
            DriverKind::AntigravityCli => self.claude(&event, event_type),
            DriverKind::Mock | DriverKind::OpenAiEndpoint | DriverKind::Acp => {
                Err(Error::DriverUnavailable)
            }
        }
    }
    fn set_session(&mut self, raw: &str) -> Result<()> {
        let session = Uuid::parse_str(raw).map_err(unavailable)?;
        if self.session.is_some_and(|previous| previous != session) {
            return Err(Error::DriverUnavailable);
        }
        self.session = Some(session);
        Ok(())
    }
    fn claude(&mut self, event: &Value, event_type: &str) -> Result<()> {
        match event_type {
            "system" if event.get("subtype").and_then(Value::as_str) == Some("init") => {
                if self.state != State::Initial {
                    return Err(Error::DriverUnavailable);
                }
                self.set_session(text(event, "session_id")?)?;
                self.state = State::Active;
            }
            "result" => {
                if text(event, "subtype")? != "success"
                    || event.get("is_error").and_then(Value::as_bool) != Some(false)
                {
                    return Err(Error::DriverUnavailable);
                }
                self.set_session(text(event, "session_id")?)?;
                self.answer = Some(answer(text(event, "result")?)?);
                if self.kind == DriverKind::ClaudeCli {
                    self.usage = event.get("usage").and_then(claude_usage);
                }
                self.state = State::Complete;
            }
            // Partial text, tool output, raw diagnostic fields and reasoning are never answers.
            _ => {}
        }
        Ok(())
    }
    fn codex(&mut self, event: &Value, event_type: &str) -> Result<()> {
        match event_type {
            "thread.started" => {
                if self.state != State::Initial {
                    return Err(Error::DriverUnavailable);
                }
                self.set_session(text(event, "thread_id")?)?;
                self.state = State::Ready;
            }
            "turn.started" => {
                if self.state != State::Ready {
                    return Err(Error::DriverUnavailable);
                }
                self.state = State::Active;
            }
            "item.started" | "item.updated" | "item.completed" => {
                if self.state != State::Active {
                    return Err(Error::DriverUnavailable);
                }
                let item = event
                    .get("item")
                    .filter(|item| item.is_object())
                    .ok_or(Error::DriverUnavailable)?;
                let item_type = text(item, "type")?;
                if event_type == "item.completed" && item_type == "agent_message" {
                    // Codex can publish commentary before the final message: keep the last completed one.
                    self.answer = Some(answer(text(item, "text")?)?);
                }
            }
            "turn.completed" => {
                if self.state != State::Active || self.answer.is_none() {
                    return Err(Error::DriverUnavailable);
                }
                let usage = event.get("usage").ok_or(Error::DriverUnavailable)?;
                let count = |field| {
                    usage
                        .get(field)
                        .and_then(Value::as_u64)
                        .ok_or(Error::DriverUnavailable)
                };
                let usage = TokenUsage {
                    input: count("input_tokens")?,
                    cached_input: count("cached_input_tokens")?,
                    output: count("output_tokens")?,
                };
                if usage.cached_input > usage.input
                    || usage.input > i64::MAX as u64
                    || usage.output > i64::MAX as u64
                {
                    return Err(Error::DriverUnavailable);
                }
                self.usage = Some(usage);
                self.state = State::Complete;
            }
            "turn.failed" | "error" => return Err(Error::DriverUnavailable),
            // Unknown progress events are bounded and ignored, never used as authority/completion.
            _ => {}
        }
        Ok(())
    }
    /// A terminal success record alone is insufficient: the supervisor must supply actual exit status.
    pub fn finish(self, exit_code: i32) -> Result<CliResult> {
        if exit_code != 0 || self.state != State::Complete {
            return Err(Error::DriverUnavailable);
        }
        Ok(CliResult {
            answer: self.answer.ok_or(Error::DriverUnavailable)?,
            session_id: self.session.ok_or(Error::DriverUnavailable)?,
            usage: self.usage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SESSION: &str = "00000000-0000-4000-8000-000000000001";
    fn started() -> Decoder {
        let mut decoder = Decoder::new(DriverKind::CodexCli).unwrap();
        decoder
            .push_line(&json!({"type":"thread.started","thread_id":SESSION}).to_string())
            .unwrap();
        decoder.push_line(r#"{"type":"turn.started"}"#).unwrap();
        decoder
    }
    fn message(decoder: &mut Decoder, text: &str) {
        decoder.push_line(&json!({"type":"item.completed","item":{"id":"reply","type":"agent_message","text":text}}).to_string()).unwrap();
    }
    fn completed(decoder: &mut Decoder) {
        decoder.push_line(r#"{"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":5}}"#).unwrap();
    }
    fn claude_success() -> String {
        json!({"type":"result","subtype":"success","is_error":false,"session_id":SESSION,"result":"final answer"}).to_string()
    }

    #[test]
    fn codex_uses_last_completed_answer_and_explicit_usage_not_tool_or_partial_text() {
        let mut decoder = started();
        decoder.push_line(r#"{"type":"item.completed","item":{"type":"command_execution","command":"do not execute","aggregated_output":"private diagnostic"}}"#).unwrap();
        message(&mut decoder, "commentary");
        decoder
            .push_line(
                r#"{"type":"item.updated","item":{"type":"agent_message","text":"partial"}}"#,
            )
            .unwrap();
        message(&mut decoder, "final answer");
        completed(&mut decoder);
        let result = decoder.finish(0).unwrap();
        assert_eq!(result.answer, "final answer");
        assert_eq!(result.session_id.to_string(), SESSION);
        assert_eq!(
            result.usage,
            Some(TokenUsage {
                input: 100,
                cached_input: 80,
                output: 5
            })
        );
    }
    #[test]
    fn unrepresentable_usage_counts_fail_without_a_partial_success() {
        for (input, output) in [(u64::MAX, 1), (1, u64::MAX)] {
            let mut decoder = started();
            message(&mut decoder, "answer");
            assert!(decoder.push_line(&json!({"type":"turn.completed","usage":{"input_tokens":input,"cached_input_tokens":0,"output_tokens":output}}).to_string()).is_err());
            assert!(decoder.finish(0).is_err());
        }
    }
    #[test]
    fn claude_result_usage_counts_cache_inside_input() {
        let mut decoder = Decoder::new(DriverKind::ClaudeCli).unwrap();
        decoder
            .push_line(&json!({"type":"system","subtype":"init","session_id":SESSION}).to_string())
            .unwrap();
        let result = json!({"type":"result","subtype":"success","is_error":false,"session_id":SESSION,"result":"final answer","usage":{"input_tokens":3,"cache_creation_input_tokens":500,"cache_read_input_tokens":14000,"output_tokens":7}});
        decoder.push_line(&result.to_string()).unwrap();
        let usage = decoder.finish(0).unwrap().usage;
        assert_eq!(
            usage,
            Some(botbook_core::usage::TokenUsage {
                input: 14503,
                cached_input: 14000,
                output: 7
            })
        );
    }
    #[test]
    fn claude_accepts_single_json_result_or_stream_final_and_ignores_partial_text() {
        for kind in [DriverKind::ClaudeCli, DriverKind::AntigravityCli] {
            for stream in [false, true] {
                let mut decoder = Decoder::new(kind).unwrap();
                if stream {
                    decoder
                        .push_line(
                            &json!({"type":"system","subtype":"init","session_id":SESSION})
                                .to_string(),
                        )
                        .unwrap();
                    decoder
                        .push_line(
                            r#"{"type":"stream_event","event":{"delta":{"text":"partial"}}}"#,
                        )
                        .unwrap();
                }
                decoder.push_line(&claude_success()).unwrap();
                let result = decoder.finish(0).unwrap();
                assert_eq!(result.answer, "final answer");
                assert!(result.usage.is_none());
            }
        }
    }
    #[test]
    fn failure_latches_and_does_not_reflect_provider_diagnostics() {
        for line in [
            r#"{"type":"turn.failed","error":{"message":"secret fixture value"}}"#,
            r#"{"type":"error","message":"secret fixture value"}"#,
            "invalid secret fixture value",
        ] {
            let mut decoder = started();
            message(&mut decoder, "partial answer");
            assert_eq!(
                decoder.push_line(line).unwrap_err().to_string(),
                "driver_unavailable"
            );
            assert!(decoder.push_line(r#"{"type":"turn.completed","usage":{"input_tokens":1,"cached_input_tokens":0,"output_tokens":1}}"#).is_err());
            assert!(decoder.finish(0).is_err());
        }
        let mut decoder = Decoder::new(DriverKind::ClaudeCli).unwrap();
        assert!(decoder.push_line(r#"{"type":"result","subtype":"error_max_turns","is_error":true,"errors":["secret fixture value"]}"#).is_err());
        assert!(decoder.push_line(&claude_success()).is_err());
    }
    #[test]
    fn exit_failure_truncation_and_trailing_records_cannot_publish_success() {
        let mut decoder = started();
        message(&mut decoder, "incomplete");
        assert!(decoder.finish(0).is_err());
        let mut decoder = started();
        message(&mut decoder, "answer");
        completed(&mut decoder);
        assert!(decoder.finish(1).is_err());
        let mut decoder = Decoder::new(DriverKind::ClaudeCli).unwrap();
        decoder.push_line(&claude_success()).unwrap();
        assert!(
            decoder
                .push_line(r#"{"type":"result","is_error":true}"#)
                .is_err()
        );
        assert!(decoder.finish(0).is_err());
    }
    #[test]
    fn bounds_apply_to_lines_transcripts_and_final_utf8_bytes() {
        let mut decoder = started();
        assert!(decoder.push_line(&"x".repeat(MAX_LINE + 1)).is_err());
        let mut decoder = started();
        let record = json!({"type":"progress","text":"x".repeat(1024)}).to_string();
        let mut failed = false;
        for _ in 0..1024 {
            if decoder.push_line(&record).is_err() {
                failed = true;
                break;
            }
        }
        assert!(failed);
        let mut decoder = started();
        let record = json!({"type":"item.completed","item":{"type":"agent_message","text":"ž".repeat(MAX_ANSWER / 2 + 1)}}).to_string();
        assert!(decoder.push_line(&record).is_err());
    }
    #[test]
    fn malformed_identity_order_usage_and_success_flags_are_rejected() {
        assert!(Decoder::new(DriverKind::Mock).is_err());
        let mut decoder = Decoder::new(DriverKind::CodexCli).unwrap();
        assert!(decoder.push_line(r#"{"type":"turn.started"}"#).is_err());
        let mut decoder = started();
        message(&mut decoder, "answer");
        assert!(decoder.push_line(r#"{"type":"turn.completed","usage":{"input_tokens":1,"cached_input_tokens":2,"output_tokens":0}}"#).is_err());
        for field in ["subtype", "is_error", "session_id", "result"] {
            let mut record: Value = serde_json::from_str(&claude_success()).unwrap();
            record.as_object_mut().unwrap().remove(field);
            let mut decoder = Decoder::new(DriverKind::ClaudeCli).unwrap();
            assert!(decoder.push_line(&record.to_string()).is_err());
        }
        let mut decoder = Decoder::new(DriverKind::ClaudeCli).unwrap();
        decoder
            .push_line(
                &json!({"type":"system","subtype":"init","session_id":Uuid::new_v4()}).to_string(),
            )
            .unwrap();
        assert!(decoder.push_line(&claude_success()).is_err());
    }

    #[test]
    fn web_calls_name_queries_and_addresses_only() {
        let claude = json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","name":"WebSearch","input":{"query":"rust release"}},
            {"type":"tool_use","name":"WebFetch","input":{"url":format!("https://e.test/{}", "a".repeat(500)),"prompt":"private"}},
            {"type":"text","text":"private"}]}});
        let calls = web_calls(&claude);
        assert_eq!(calls[0], "WebSearch: rust release");
        assert!(calls[1].starts_with("WebFetch: https://e.test/") && calls[1].len() < 220);
        assert_eq!(calls.len(), 2);
        let codex = json!({"type":"item.completed","item":{"type":"web_search","query":"q","action":{"type":"open_page","url":"https://e.test"}}});
        assert_eq!(web_calls(&codex), ["WebFetch: https://e.test"]);
    }
}
