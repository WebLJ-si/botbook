//! One JSON object per line on stderr, for `docker logs`.
//!
//! Callers pass identifiers, statuses, timings and sizes. Never pass credentials, request or
//! response bodies, prompts, answers, headers or query strings.

use serde_json::{Value, json};
use std::{io::Write, time::SystemTime};

#[derive(Clone, Copy)]
pub enum Level {
    Info,
    Warn,
    Error,
}

fn encode(level: Level, event: &str, mut fields: Value, timestamp_unix_ms: u64) -> String {
    if !fields.is_object() {
        fields = json!({});
    }
    fields["kind"] = json!("log");
    fields["level"] = json!(match level {
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    });
    fields["event"] = json!(event);
    fields["timestamp_unix_ms"] = json!(timestamp_unix_ms);
    fields.to_string()
}

/// A closed stderr must not alter daemon behavior.
pub fn emit(level: Level, event: &str, fields: Value) {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let _ = writeln!(
        std::io::stderr().lock(),
        "{}",
        encode(level, event, fields, now)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_is_one_json_line_and_fields_cannot_replace_the_envelope() {
        let line = encode(
            Level::Warn,
            "task_failed",
            json!({"kind":"spoof","level":"spoof","detail":"a\nb"}),
            7,
        );
        assert!(!line.contains('\n'));
        let record: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(record["kind"], "log");
        assert_eq!(record["level"], "warn");
        assert_eq!(record["event"], "task_failed");
        assert_eq!(record["timestamp_unix_ms"], 7);
        assert_eq!(record["detail"], "a\nb");
    }
}
