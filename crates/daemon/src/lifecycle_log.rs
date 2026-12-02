//! Content-free structured lifecycle records for daemon process boundaries.
//!
//! Every field except the numeric timestamp and optional duration is selected from fixed enums.
//! In particular, callers cannot attach task input, identifiers, credentials, or provider errors.

use std::{io::Write, time::Duration};

#[derive(Clone, Copy)]
pub enum Component {
    Daemon,
    HttpServer,
    TaskWorker,
    ChannelSupervisor,
    CollaborationWorker,
    DiagnosticForwarder,
}

impl Component {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Daemon => "daemon",
            Self::HttpServer => "http_server",
            Self::TaskWorker => "task_worker",
            Self::ChannelSupervisor => "channel_supervisor",
            Self::CollaborationWorker => "collaboration_worker",
            Self::DiagnosticForwarder => "diagnostic_forwarder",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Event {
    Started,
    Stopping,
    Stopped,
    UnexpectedExit,
    Failure,
    Panic,
}

impl Event {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Stopping => "stopping",
            Self::Stopped => "stopped",
            Self::UnexpectedExit => "unexpected_exit",
            Self::Failure => "failure",
            Self::Panic => "panic",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Error,
    Unexpected,
    Failure,
}

impl Outcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Unexpected => "unexpected",
            Self::Failure => "failure",
        }
    }
}

fn encode(
    component: Component,
    event: Event,
    outcome: Outcome,
    duration: Option<Duration>,
    timestamp_unix_ms: u128,
) -> String {
    let mut record = serde_json::json!({
        "kind": "lifecycle",
        "component": component.as_str(),
        "event": event.as_str(),
        "outcome": outcome.as_str(),
        "timestamp_unix_ms": timestamp_unix_ms,
    });
    if let Some(duration) = duration {
        record["duration_ms"] =
            serde_json::json!(duration.as_millis().min(u64::MAX as u128) as u64);
    }
    record.to_string()
}

/// Write one JSON object per line. A closed stderr must not alter daemon behavior.
pub fn emit(component: Component, event: Event, outcome: Outcome, duration: Option<Duration>) {
    let timestamp_unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let line = encode(component, event, outcome, duration, timestamp_unix_ms);
    let _ = writeln!(std::io::stderr().lock(), "{line}");
    if outcome != Outcome::Ok {
        botbook_core::log::keep(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeSet;

    #[test]
    fn lifecycle_records_have_fixed_bounded_schema() {
        let encoded = encode(
            Component::TaskWorker,
            Event::Started,
            Outcome::Ok,
            Some(Duration::from_millis(12)),
            1_700_000_000_000,
        );
        let record: Value = serde_json::from_str(&encoded).unwrap();
        let keys = record
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        assert_eq!(
            keys,
            BTreeSet::from([
                "component",
                "duration_ms",
                "event",
                "kind",
                "outcome",
                "timestamp_unix_ms",
            ])
        );
        assert_eq!(record["kind"], "lifecycle");
        assert_eq!(record["component"], "task_worker");
        assert_eq!(record["event"], "started");
        assert_eq!(record["outcome"], "ok");
        assert_eq!(record["duration_ms"], 12);
    }

    #[test]
    fn failure_and_worker_events_cannot_include_dynamic_content() {
        let encoded = encode(
            Component::DiagnosticForwarder,
            Event::UnexpectedExit,
            Outcome::Unexpected,
            None,
            1_700_000_000_000,
        );
        let record: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(record["component"], "diagnostic_forwarder");
        assert_eq!(record["event"], "unexpected_exit");
        assert_eq!(record["outcome"], "unexpected");
        assert!(record.get("error").is_none());
        assert!(record.get("message").is_none());
        assert!(record.get("task_id").is_none());
        assert!(record.get("organization_id").is_none());
        assert!(!encoded.contains("prompt"));
        assert!(!encoded.contains("credential"));
    }
}
