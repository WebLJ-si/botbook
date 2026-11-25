//! Bounded, read-only F2 inefficiency observations. Task content never leaves this module.
use super::{OrgStore, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result,
    inefficiency::{InefficiencyReport, InefficiencySignal, InefficiencySignalKind},
};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::params;
use sha2::Sha256;
use std::collections::BTreeMap;

const WINDOW_SECONDS: i64 = 7 * 24 * 60 * 60;
const MAX_SAMPLE: i64 = 200;
const MAX_INPUT_BYTES: usize = 2048;
const MAX_SIGNAL_GROUPS: usize = 10;
const MAX_TASK_IDS_PER_SIGNAL: usize = 8;
type HmacSha256 = Hmac<Sha256>;

impl OrgStore {
    /// Returns metadata-only repeated-input/failure signals over a bounded recent sample.
    /// HMAC fingerprints are ephemeral; no content, fingerprint, or task state is modified.
    pub fn inefficiency_report(&self, actor: &Principal) -> Result<InefficiencyReport> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let end = now()?;
        let start = end.checked_sub(WINDOW_SECONDS).ok_or(Error::Storage)?;
        let mut statement = tx
            .prepare(
                "SELECT id,
                    CASE WHEN length(CAST(input AS BLOB))<=?1 THEN input ELSE '' END,
                    length(CAST(input AS BLOB)),state,error_key
             FROM tasks WHERE created_at>=?2 AND created_at<=?3
             ORDER BY created_at DESC,id DESC LIMIT ?4",
            )
            .map_err(storage)?;
        let mut rows = statement
            .query(params![MAX_INPUT_BYTES as i64, start, end, MAX_SAMPLE + 1])
            .map_err(storage)?;
        let mut sample = Vec::with_capacity(MAX_SAMPLE as usize);
        let mut truncated = false;
        let mut oversized = 0_u32;
        while let Some(row) = rows.next().map_err(storage)? {
            if sample.len() == MAX_SAMPLE as usize {
                truncated = true;
                break;
            }
            let id = uuid(row.get(0).map_err(storage)?)?;
            let input: String = row.get(1).map_err(storage)?;
            let input_bytes: i64 = row.get(2).map_err(storage)?;
            let state: String = row.get(3).map_err(storage)?;
            let error_key: Option<String> = row.get(4).map_err(storage)?;
            if usize::try_from(input_bytes).map_or(true, |n| n > MAX_INPUT_BYTES) {
                oversized = oversized.saturating_add(1);
            }
            sample.push((id, input, input_bytes, state, error_key));
        }
        drop(rows);
        drop(statement);
        tx.commit().map_err(storage)?;

        let mut repeated_inputs: BTreeMap<Vec<u8>, Vec<botbook_core::Uuid>> = BTreeMap::new();
        let mut repeated_failures: BTreeMap<String, Vec<botbook_core::Uuid>> = BTreeMap::new();
        for (id, input, input_bytes, state, error_key) in &sample {
            if usize::try_from(*input_bytes).is_ok_and(|n| n <= MAX_INPUT_BYTES) {
                let normalized = input
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                if !normalized.is_empty() {
                    let mut mac =
                        HmacSha256::new_from_slice(self.key.expose_bytes()).map_err(storage)?;
                    mac.update(b"botbook-f2-inefficiency-input-v1\0");
                    mac.update(normalized.as_bytes());
                    repeated_inputs
                        .entry(mac.finalize().into_bytes().to_vec())
                        .or_default()
                        .push(*id);
                }
            }
            if state == "failed"
                && let Some(key) = error_key.as_ref().filter(|key| !key.is_empty())
            {
                repeated_failures.entry(key.clone()).or_default().push(*id);
            }
        }
        let mut signals = Vec::new();
        for ids in repeated_inputs.into_values().filter(|ids| ids.len() > 1) {
            signals.push(signal(InefficiencySignalKind::RepeatedInput, ids));
        }
        for ids in repeated_failures.into_values().filter(|ids| ids.len() > 1) {
            signals.push(signal(InefficiencySignalKind::RepeatedFailure, ids));
        }
        signals.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| format!("{:?}", a.kind).cmp(&format!("{:?}", b.kind)))
        });
        signals.truncate(MAX_SIGNAL_GROUPS);
        Ok(InefficiencyReport {
            window_start: start,
            window_end: end,
            sampled_tasks: u32::try_from(sample.len()).map_err(storage)?,
            sample_truncated: truncated,
            oversized_inputs_skipped: oversized,
            signals,
        })
    }
}

fn signal(kind: InefficiencySignalKind, ids: Vec<botbook_core::Uuid>) -> InefficiencySignal {
    let count = u32::try_from(ids.len()).unwrap_or(u32::MAX);
    InefficiencySignal {
        kind,
        count,
        task_ids: ids.into_iter().take(MAX_TASK_IDS_PER_SIGNAL).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{Error, Secret};

    #[test]
    fn repeated_failures_and_oversized_inputs_are_metadata_only_and_observe_only() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Detector test",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let first = db
            .enqueue(&actor, "first private input", false, false, "first")
            .unwrap();
        let second = db
            .enqueue(&actor, "second private input", false, false, "second")
            .unwrap();
        let oversized_input = "x".repeat(MAX_INPUT_BYTES + 1);
        db.enqueue(&actor, &oversized_input, false, false, "oversized")
            .unwrap();
        for expected in [first.id, second.id] {
            let task = db.claim().unwrap().unwrap();
            assert_eq!(task.id, expected);
            db.fail(task.id, &Error::DriverUnavailable).unwrap();
        }

        let audit_before_report = db.verify_audit().unwrap();
        let report = db.inefficiency_report(&actor).unwrap();
        assert_eq!(report.sampled_tasks, 3);
        assert_eq!(report.oversized_inputs_skipped, 1);
        let failure = report
            .signals
            .iter()
            .find(|signal| matches!(signal.kind, InefficiencySignalKind::RepeatedFailure))
            .unwrap();
        assert_eq!(failure.count, 2);
        assert_eq!(db.task(&actor, first.id).unwrap().state, "failed");
        assert_eq!(db.task(&actor, second.id).unwrap().state, "failed");
        assert_eq!(db.verify_audit().unwrap(), audit_before_report);
        let plan: String = db.conn.query_row(
            "EXPLAIN QUERY PLAN SELECT id FROM tasks WHERE created_at>=?1 AND created_at<=?2 ORDER BY created_at DESC,id DESC LIMIT ?3",
            params![0_i64, 1_i64, MAX_SAMPLE + 1],
            |row| row.get(3),
        ).unwrap();
        assert!(plan.contains("tasks_created_at_id"));
    }

    #[test]
    fn inefficiency_sample_is_capped_and_marks_truncation() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Detector bounds",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        for index in 0..=MAX_SAMPLE {
            db.enqueue(&actor, "repeat", false, false, &format!("bounded-{index}"))
                .unwrap();
        }
        let report = db.inefficiency_report(&actor).unwrap();
        assert_eq!(report.sampled_tasks, MAX_SAMPLE as u32);
        assert!(report.sample_truncated);
        assert_eq!(report.signals.len(), 1);
        assert_eq!(report.signals[0].count, MAX_SAMPLE as u32);
        assert_eq!(report.signals[0].task_ids.len(), MAX_TASK_IDS_PER_SIGNAL);
    }
}
