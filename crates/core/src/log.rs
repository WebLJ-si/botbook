//! One JSON object per line on stderr, for `docker logs`.
//!
//! Callers pass identifiers, statuses, timings and sizes. Never pass credentials, request or
//! response bodies, prompts, answers, headers or query strings.

use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

/// A file of the last warnings and errors that survives restarts, for `serverctl errors`.
static JOURNAL: OnceLock<PathBuf> = OnceLock::new();
static JOURNAL_LOCK: Mutex<()> = Mutex::new(());
const JOURNAL_LIMIT: u64 = 1 << 20;

pub fn journal_path(root: &Path) -> PathBuf {
    root.join("logs").join("errors.jsonl")
}

/// Starts keeping errors under `root`. Without this call nothing is written, so tests stay clean.
pub fn keep_errors_in(root: &Path) {
    let _ = JOURNAL.set(journal_path(root));
}

/// Best effort: a full disk or a missing folder must never change what the server does.
pub fn keep(line: &str) {
    let Some(path) = JOURNAL.get() else { return };
    let Ok(_guard) = JOURNAL_LOCK.lock() else {
        return;
    };
    let Some(folder) = path.parent() else { return };
    let _ = std::fs::create_dir_all(folder);
    if std::fs::metadata(path).is_ok_and(|m| m.len() > JOURNAL_LIMIT) {
        let _ = std::fs::rename(path, path.with_extension("jsonl.1"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// Last `limit` journal lines, oldest first, across the current and the rotated file.
pub fn read_journal(root: &Path, limit: usize) -> Vec<String> {
    let path = journal_path(root);
    let mut lines = Vec::new();
    for file in [path.with_extension("jsonl.1"), path] {
        if let Ok(text) = std::fs::read_to_string(file) {
            lines.extend(text.lines().map(str::to_owned));
        }
    }
    let skip = lines.len().saturating_sub(limit);
    lines.split_off(skip)
}

/// Probing floods (wrong tokens, missing pages) stay on stderr; they would push real errors out.
fn worth_keeping(level: Level, event: &str, fields: &Value) -> bool {
    match level {
        Level::Info => false,
        Level::Error => true,
        Level::Warn => {
            !(event == "http_request"
                && matches!(fields["status"].as_u64(), Some(401 | 403 | 404 | 429)))
        }
    }
}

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
    let keep_it = worth_keeping(level, event, &fields);
    let line = encode(level, event, fields, now);
    let _ = writeln!(std::io::stderr().lock(), "{line}");
    if keep_it {
        keep(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_problems_reach_the_journal() {
        let probe = json!({"status": 401});
        assert!(!worth_keeping(Level::Warn, "http_request", &probe));
        assert!(worth_keeping(
            Level::Warn,
            "http_request",
            &json!({"status": 400})
        ));
        assert!(worth_keeping(Level::Warn, "task_failed", &probe));
        assert!(worth_keeping(Level::Error, "http_request", &probe));
        assert!(!worth_keeping(
            Level::Info,
            "http_request",
            &json!({"status": 500})
        ));
    }

    #[test]
    fn the_journal_rotates_and_returns_the_newest_lines() {
        let dir = tempfile::tempdir().unwrap();
        keep_errors_in(dir.path());
        let path = journal_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, vec![b'x'; JOURNAL_LIMIT as usize + 1]).unwrap();
        keep("{\"n\":1}");
        keep("{\"n\":2}");
        assert!(path.with_extension("jsonl.1").is_file());
        assert_eq!(read_journal(dir.path(), 5).len(), 3);
        assert_eq!(read_journal(dir.path(), 1), ["{\"n\":2}"]);
    }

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
