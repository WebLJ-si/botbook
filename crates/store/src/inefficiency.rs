//! Bounded, read-only F2 inefficiency observations. Task content never leaves this module.
use super::{OrgStore, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result,
    inefficiency::{
        InefficiencyReport, InefficiencySignal, InefficiencySignalBasis, InefficiencySignalKind,
    },
};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::params;
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet};

const WINDOW_SECONDS: i64 = 7 * 24 * 60 * 60;
const MAX_SAMPLE: i64 = 200;
const MAX_BUS_REQUEST_SAMPLE: i64 = 200;
const MAX_RECENT_PROGRESS_EVENTS: i64 = 20;
const MIN_NO_PROGRESS_RUN_EVENTS: usize = 3;
const MIN_NO_PROGRESS_TASKS_PER_AGENT: usize = 2;
const MAX_INPUT_BYTES: usize = 2048;
const MAX_SIGNAL_GROUPS: usize = 10;
const MAX_TASK_IDS_PER_SIGNAL: usize = 8;
const MIN_NEAR_DUPLICATE_TOKENS: usize = 4;
const NEAR_DUPLICATE_SIMILARITY_NUMERATOR: usize = 4;
const NEAR_DUPLICATE_SIMILARITY_DENOMINATOR: usize = 5;
type HmacSha256 = Hmac<Sha256>;

impl OrgStore {
    /// Returns metadata-only signals over bounded recent task and completed-request samples.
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

        let mut no_progress_by_agent: BTreeMap<botbook_core::Uuid, Vec<botbook_core::Uuid>> =
            BTreeMap::new();
        let mut agent_statement = tx
            .prepare("SELECT agent_id FROM tasks WHERE id=?1")
            .map_err(storage)?;
        let mut progress_statement = tx
            .prepare(
                "SELECT kind FROM events INDEXED BY events_task
                 WHERE task_id=?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(storage)?;
        let mut structured_outcome_statement = tx
            .prepare(
                "SELECT
                    EXISTS(SELECT 1 FROM task_result_submissions WHERE task_id=?1)
                    OR EXISTS(SELECT 1 FROM artifact_task_transfers WHERE sender_task_id=?1)
                    OR EXISTS(SELECT 1 FROM artifact_task_transfers WHERE recipient_task_id=?1)",
            )
            .map_err(storage)?;
        for (task_id, _, _, task_state, _) in &sample {
            if task_state != "completed" {
                continue;
            }
            let agent_id: String = agent_statement
                .query_row([task_id.to_string()], |row| row.get(0))
                .map_err(storage)?;
            let agent_id = uuid(agent_id)?;
            let mut events = progress_statement
                .query(params![task_id.to_string(), MAX_RECENT_PROGRESS_EVENTS])
                .map_err(storage)?;
            let mut recent_run_events = 0_usize;
            while let Some(event) = events.next().map_err(storage)? {
                let kind: String = event.get(0).map_err(storage)?;
                if kind == "running" {
                    recent_run_events += 1;
                }
            }
            drop(events);
            if recent_run_events < MIN_NO_PROGRESS_RUN_EVENTS {
                continue;
            }
            let has_structured_outcome: bool = structured_outcome_statement
                .query_row([task_id.to_string()], |row| row.get(0))
                .map_err(storage)?;
            if !has_structured_outcome {
                no_progress_by_agent
                    .entry(agent_id)
                    .or_default()
                    .push(*task_id);
            }
        }
        drop(agent_statement);
        drop(progress_statement);
        drop(structured_outcome_statement);
        let no_progress_groups: Vec<_> = no_progress_by_agent
            .into_values()
            .filter(|tasks| tasks.len() >= MIN_NO_PROGRESS_TASKS_PER_AGENT)
            .collect();

        let mut statement = tx
            .prepare(
                "SELECT b.room_id,b.sender_agent_id,b.recipient_agent_id,b.sender_task_id,b.task_id,
                        d.task_id IS NOT NULL,o.task_id IS NOT NULL,s.agent_id,r.agent_id
                 FROM (
                     SELECT room_id,sender_agent_id,recipient_agent_id,sender_task_id,task_id,created_at,id
                     FROM agent_bus_requests INDEXED BY agent_bus_requests_completed_recent
                     WHERE state='completed' AND created_at>=?1 AND created_at<=?2
                     ORDER BY created_at DESC,id DESC LIMIT ?3
                 ) b
                 JOIN tasks s ON s.id=b.sender_task_id
                 JOIN tasks r ON r.id=b.task_id
                 LEFT JOIN collaboration_dispatch d
                     ON d.task_id=b.sender_task_id AND d.agent_id=b.sender_agent_id AND d.room_id=b.room_id
                 LEFT JOIN collaboration_message_owners o
                     ON o.task_id=d.task_id AND o.agent_id=d.agent_id AND o.room_id=d.room_id AND o.message_id=d.message_id
                 ORDER BY b.created_at DESC,b.id DESC",
            )
            .map_err(storage)?;
        let mut rows = statement
            .query(params![start, end, MAX_BUS_REQUEST_SAMPLE + 1])
            .map_err(storage)?;
        let mut bus_requests = Vec::with_capacity(MAX_BUS_REQUEST_SAMPLE as usize);
        let mut bus_request_sample_truncated = false;
        let mut sampled_completed_bus_requests = 0_usize;
        while let Some(row) = rows.next().map_err(storage)? {
            if sampled_completed_bus_requests == MAX_BUS_REQUEST_SAMPLE as usize {
                bus_request_sample_truncated = true;
                break;
            }
            sampled_completed_bus_requests += 1;
            let room_id = uuid(row.get(0).map_err(storage)?)?;
            let sender_agent_id = uuid(row.get(1).map_err(storage)?)?;
            let recipient_agent_id = uuid(row.get(2).map_err(storage)?)?;
            let sender_task_id = uuid(row.get(3).map_err(storage)?)?;
            let recipient_task_id = uuid(row.get(4).map_err(storage)?)?;
            let has_owner_dispatch: bool = row.get(5).map_err(storage)?;
            let has_message_owner: bool = row.get(6).map_err(storage)?;
            let task_sender_agent_id: String = row.get(7).map_err(storage)?;
            let task_recipient_agent_id: String = row.get(8).map_err(storage)?;
            if has_owner_dispatch
                && has_message_owner
                && task_sender_agent_id == sender_agent_id.to_string()
                && task_recipient_agent_id == recipient_agent_id.to_string()
            {
                bus_requests.push((
                    room_id,
                    sender_agent_id,
                    recipient_agent_id,
                    sender_task_id,
                    recipient_task_id,
                ));
            }
        }
        drop(rows);
        drop(statement);
        tx.commit().map_err(storage)?;

        let mut repeated_inputs: BTreeMap<Vec<u8>, Vec<botbook_core::Uuid>> = BTreeMap::new();
        let mut repeated_failures: BTreeMap<String, Vec<botbook_core::Uuid>> = BTreeMap::new();
        let mut normalized_inputs = Vec::with_capacity(sample.len());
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
                normalized_inputs.push((!normalized.is_empty()).then_some(normalized));
            } else {
                normalized_inputs.push(None);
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
        for ids in near_duplicate_groups(&sample, &normalized_inputs) {
            signals.push(signal(InefficiencySignalKind::NearDuplicateInput, ids));
        }
        for ids in ping_pong_groups(&bus_requests) {
            signals.push(signal(InefficiencySignalKind::PingPong, ids));
        }
        for ids in no_progress_groups {
            signals.push(signal(InefficiencySignalKind::NoProgress, ids));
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
            sampled_completed_bus_requests: u32::try_from(sampled_completed_bus_requests)
                .map_err(storage)?,
            completed_bus_request_sample_truncated: bus_request_sample_truncated,
            signals,
        })
    }
}

#[derive(Default)]
struct ReciprocalBusCalls {
    forward: BTreeSet<(botbook_core::Uuid, botbook_core::Uuid)>,
    reverse: BTreeSet<(botbook_core::Uuid, botbook_core::Uuid)>,
}

/// Detects two completed calls in each direction for one agent pair and room.
/// Calls come from four or more distinct owner tasks, so the signal does not repeat
/// the store's separate one-request-per-task safety guard.
fn ping_pong_groups(
    requests: &[(
        botbook_core::Uuid,
        botbook_core::Uuid,
        botbook_core::Uuid,
        botbook_core::Uuid,
        botbook_core::Uuid,
    )],
) -> Vec<Vec<botbook_core::Uuid>> {
    let mut pairs: BTreeMap<
        (botbook_core::Uuid, botbook_core::Uuid, botbook_core::Uuid),
        ReciprocalBusCalls,
    > = BTreeMap::new();
    for (room, sender, recipient, sender_task, recipient_task) in requests {
        let (first_agent, second_agent, forward) = if sender < recipient {
            (*sender, *recipient, true)
        } else {
            (*recipient, *sender, false)
        };
        let pair = pairs.entry((*room, first_agent, second_agent)).or_default();
        let calls = if forward {
            &mut pair.forward
        } else {
            &mut pair.reverse
        };
        calls.insert((*sender_task, *recipient_task));
    }

    pairs
        .into_values()
        .filter_map(|pair| {
            if pair.forward.len() < 2 || pair.reverse.len() < 2 {
                return None;
            }
            let forward_senders: BTreeSet<_> =
                pair.forward.iter().map(|(sender, _)| *sender).collect();
            let reverse_senders: BTreeSet<_> =
                pair.reverse.iter().map(|(sender, _)| *sender).collect();
            let sender_tasks: BTreeSet<_> =
                forward_senders.union(&reverse_senders).copied().collect();
            let recipient_tasks: BTreeSet<_> = pair
                .forward
                .iter()
                .chain(pair.reverse.iter())
                .map(|(_, recipient)| *recipient)
                .collect();
            if forward_senders.len() < 2
                || reverse_senders.len() < 2
                || sender_tasks.len() < 4
                || recipient_tasks.len() < 4
            {
                return None;
            }
            Some(sender_tasks.union(&recipient_tasks).copied().collect())
        })
        .collect()
}

#[cfg(test)]
mod ping_pong_group_tests {
    use super::ping_pong_groups;
    use botbook_core::Uuid;

    #[test]
    fn a_single_reciprocal_pair_does_not_meet_ping_pong_threshold() {
        let room = Uuid::new_v4();
        let agent_a = Uuid::new_v4();
        let agent_b = Uuid::new_v4();
        let task_a = Uuid::new_v4();
        let task_b = Uuid::new_v4();
        let calls = [
            (room, agent_a, agent_b, task_a, task_b),
            (room, agent_b, agent_a, task_b, task_a),
        ];
        assert!(ping_pong_groups(&calls).is_empty());
    }
}

/// Compares only bounded, in-memory word bigrams. The 200-task sample gives at most
/// 19,900 comparisons; each input is capped at 2 KiB. Similarity is a provisional
/// deterministic heuristic, not a policy threshold or an automated action.
fn near_duplicate_groups(
    sample: &[(botbook_core::Uuid, String, i64, String, Option<String>)],
    normalized_inputs: &[Option<String>],
) -> Vec<Vec<botbook_core::Uuid>> {
    let shingles: Vec<Option<Vec<(String, String)>>> = normalized_inputs
        .iter()
        .map(|input| {
            let input = input.as_deref()?;
            let tokens: Vec<_> = input.split_whitespace().collect();
            if tokens.len() < MIN_NEAR_DUPLICATE_TOKENS {
                return None;
            }
            let mut pairs: Vec<_> = tokens
                .windows(2)
                .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
                .collect();
            pairs.sort_unstable();
            pairs.dedup();
            Some(pairs)
        })
        .collect();
    let mut edges = vec![Vec::new(); sample.len()];
    for left in 0..sample.len() {
        let Some(left_shingles) = shingles[left].as_ref() else {
            continue;
        };
        for right in (left + 1)..sample.len() {
            if normalized_inputs[left] == normalized_inputs[right] {
                continue;
            }
            let Some(right_shingles) = shingles[right].as_ref() else {
                continue;
            };
            if similar_shingles(left_shingles, right_shingles) {
                edges[left].push(right);
                edges[right].push(left);
            }
        }
    }

    let mut visited = vec![false; sample.len()];
    let mut groups = Vec::new();
    for start in 0..sample.len() {
        if visited[start] || edges[start].is_empty() {
            continue;
        }
        let mut stack = vec![start];
        let mut group = Vec::new();
        visited[start] = true;
        while let Some(index) = stack.pop() {
            group.push(sample[index].0);
            for neighbor in edges[index].iter().copied() {
                if !visited[neighbor] {
                    visited[neighbor] = true;
                    stack.push(neighbor);
                }
            }
        }
        groups.push(group);
    }
    groups
}

fn similar_shingles(left: &[(String, String)], right: &[(String, String)]) -> bool {
    let (mut left_index, mut right_index, mut intersection) = (0, 0, 0);
    while left_index < left.len() && right_index < right.len() {
        match left[left_index].cmp(&right[right_index]) {
            std::cmp::Ordering::Less => left_index += 1,
            std::cmp::Ordering::Greater => right_index += 1,
            std::cmp::Ordering::Equal => {
                intersection += 1;
                left_index += 1;
                right_index += 1;
            }
        }
    }
    let union = left.len() + right.len() - intersection;
    union > 0
        && intersection * NEAR_DUPLICATE_SIMILARITY_DENOMINATOR
            >= union * NEAR_DUPLICATE_SIMILARITY_NUMERATOR
}

fn signal(kind: InefficiencySignalKind, ids: Vec<botbook_core::Uuid>) -> InefficiencySignal {
    let count = u32::try_from(ids.len()).unwrap_or(u32::MAX);
    let basis = match kind {
        InefficiencySignalKind::RepeatedInput => InefficiencySignalBasis::RepeatedInputFingerprint,
        InefficiencySignalKind::NearDuplicateInput => {
            InefficiencySignalBasis::NearDuplicateWordBigrams
        }
        InefficiencySignalKind::PingPong => InefficiencySignalBasis::ReciprocalCompletedBusCalls,
        InefficiencySignalKind::NoProgress => {
            InefficiencySignalBasis::RepeatedRunsWithoutStructuredOutcome
        }
        InefficiencySignalKind::RepeatedFailure => InefficiencySignalBasis::RepeatedFailureKey,
    };
    InefficiencySignal {
        kind,
        basis,
        count,
        task_ids: ids.into_iter().take(MAX_TASK_IDS_PER_SIGNAL).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{DriverKind, EnqueueRequest, Error, Execution, Secret};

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

    #[test]
    fn synthetic_repeating_agent_near_duplicate_inputs_are_observed_without_action() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Near duplicate detector",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(&actor, "repeat-agent-profile", DriverKind::Mock, false)
            .unwrap();
        let agent = db
            .create_agent(&actor, "synthetic-repeating-agent", profile.id)
            .unwrap();
        let first_text = "summarize the quarterly invoice status for the finance team";
        let second_text = "summarize the quarterly invoice status for the finance team today";
        let unrelated_text = "rotate the staging database credentials after deployment";
        let first = db
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: first_text,
                    shared: false,
                    approval: false,
                    key: "repeat-agent-1",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        let second = db
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: second_text,
                    shared: false,
                    approval: false,
                    key: "repeat-agent-2",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        db.enqueue(&actor, unrelated_text, false, false, "other-agent")
            .unwrap();
        let audit_before_report = db.verify_audit().unwrap();

        let report = db.inefficiency_report(&actor).unwrap();
        let near_duplicate = report
            .signals
            .iter()
            .find(|signal| matches!(signal.kind, InefficiencySignalKind::NearDuplicateInput))
            .unwrap();
        assert_eq!(near_duplicate.count, 2);
        assert_eq!(near_duplicate.task_ids.len(), 2);
        assert!(near_duplicate.task_ids.contains(&first.id));
        assert!(near_duplicate.task_ids.contains(&second.id));
        let response = serde_json::to_string(&report).unwrap();
        assert!(!response.contains("quarterly invoice"));
        assert!(!response.contains("staging database"));
        assert_eq!(db.task(&actor, first.id).unwrap().state, "queued");
        assert_eq!(db.task(&actor, second.id).unwrap().state, "queued");
        assert_eq!(db.verify_audit().unwrap(), audit_before_report);
    }

    #[test]
    fn synthetic_alternating_agent_calls_report_ping_pong_without_mutation_or_content() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Ping pong detector",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile_a = db
            .create_profile(&actor, "ping-pong-profile-a", DriverKind::Mock, false)
            .unwrap();
        let profile_b = db
            .create_profile(&actor, "ping-pong-profile-b", DriverKind::Mock, false)
            .unwrap();
        let agent_a = db
            .create_agent(&actor, "ping-pong-agent-a", profile_a.id)
            .unwrap();
        let agent_b = db
            .create_agent(&actor, "ping-pong-agent-b", profile_b.id)
            .unwrap();
        let room = db
            .create_group_room(&actor, "ping-pong-room", &[agent_a.id, agent_b.id])
            .unwrap();
        let mut task_ids = Vec::new();
        for index in 0..8 {
            let agent_id = if index % 2 == 0 {
                agent_a.id
            } else {
                agent_b.id
            };
            let task = db
                .enqueue_request(
                    &actor,
                    &EnqueueRequest {
                        input: "synthetic task input",
                        shared: false,
                        approval: false,
                        key: &format!("ping-pong-{index}"),
                        execution: &Execution::Agent,
                        agent_id: Some(agent_id),
                        session_id: None,
                        channel_id: None,
                    },
                )
                .unwrap();
            task_ids.push((task.id, agent_id));
        }

        let created_at = now().unwrap();
        for (call_index, (sender_index, recipient_index)) in
            [(0_usize, 1_usize), (3, 2), (4, 5), (7, 6)]
                .into_iter()
                .enumerate()
        {
            let sender_task = task_ids[sender_index].0;
            let sender_agent = task_ids[sender_index].1;
            let recipient_task = task_ids[recipient_index].0;
            let recipient_agent = task_ids[recipient_index].1;
            let message = db
                .post_human_message(
                    &actor,
                    room.id,
                    &format!("ping-pong-owner-{call_index}"),
                    "fixture-only owner provenance",
                    None,
                )
                .unwrap();
            db.conn
                .execute(
                    "INSERT INTO collaboration_dispatch(message_id,agent_id,task_id,root_message_id,room_id,authorization_token_id,context,created_at) VALUES(?1,?2,?3,?4,?5,?6,'{}',?7)",
                    params![message.id.to_string(), sender_agent.to_string(), sender_task.to_string(), message.id.to_string(), room.id.to_string(), actor.token_id.to_string(), created_at - call_index as i64],
                )
                .unwrap();
            db.conn
                .execute(
                    "INSERT INTO collaboration_message_owners(message_id,task_id,agent_id,root_message_id,room_id,assigned_at) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![message.id.to_string(), sender_task.to_string(), sender_agent.to_string(), message.id.to_string(), room.id.to_string(), created_at - call_index as i64],
                )
                .unwrap();
            db.conn
                .execute(
                    "UPDATE tasks SET state='completed' WHERE id IN (?1,?2)",
                    params![sender_task.to_string(), recipient_task.to_string()],
                )
                .unwrap();
            db.conn
                .execute(
                    "INSERT INTO agent_bus_requests(id,sender_task_id,sender_agent_id,recipient_agent_id,room_id,task_id,idempotency_key,request_json,response_json,state,deadline_at,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'completed',?10,?11,?11)",
                    params![botbook_core::Uuid::new_v4().to_string(), sender_task.to_string(), sender_agent.to_string(), recipient_agent.to_string(), room.id.to_string(), recipient_task.to_string(), format!("ping-pong-call-{call_index}"), format!("private request marker {call_index}"), format!("private response marker {call_index}"), created_at + 600, created_at - call_index as i64],
                )
                .unwrap();
        }

        let audit_before_report = db.verify_audit().unwrap();
        let task_states_before: Vec<_> = task_ids
            .iter()
            .map(|(id, _)| db.task(&actor, *id).unwrap().state)
            .collect();
        let report = db.inefficiency_report(&actor).unwrap();
        assert_eq!(report.sampled_completed_bus_requests, 4);
        assert!(!report.completed_bus_request_sample_truncated);
        let ping_pong = report
            .signals
            .iter()
            .find(|item| matches!(item.kind, InefficiencySignalKind::PingPong))
            .unwrap();
        assert_eq!(ping_pong.count, 8);
        assert_eq!(ping_pong.task_ids.len(), 8);
        let response = serde_json::to_string(&report).unwrap();
        assert!(!response.contains("private request marker"));
        assert!(!response.contains("private response marker"));
        assert!(!response.contains("fixture-only owner provenance"));
        let task_states_after: Vec<_> = task_ids
            .iter()
            .map(|(id, _)| db.task(&actor, *id).unwrap().state)
            .collect();
        assert_eq!(task_states_after, task_states_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before_report);

        let plan: String = db
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT id FROM agent_bus_requests INDEXED BY agent_bus_requests_completed_recent WHERE state='completed' AND created_at>=?1 AND created_at<=?2 ORDER BY created_at DESC,id DESC LIMIT ?3",
                params![created_at - WINDOW_SECONDS, created_at + 600, MAX_BUS_REQUEST_SAMPLE + 1],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("agent_bus_requests_completed_recent"));
    }

    #[test]
    fn repeated_runs_without_structured_outcomes_are_observed_without_action() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "No progress detector",
                "owner",
                &Secret::new("fixture owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile_a = db
            .create_profile(&actor, "no-progress-profile-a", DriverKind::Mock, false)
            .unwrap();
        let profile_b = db
            .create_profile(&actor, "no-progress-profile-b", DriverKind::Mock, false)
            .unwrap();
        let agent_a = db
            .create_agent(&actor, "no-progress-agent-a", profile_a.id)
            .unwrap();
        let agent_b = db
            .create_agent(&actor, "no-progress-agent-b", profile_b.id)
            .unwrap();
        let mut tasks = Vec::new();
        for (index, agent_id) in [
            agent_a.id, agent_a.id, agent_a.id, agent_a.id, agent_a.id, agent_b.id,
        ]
        .into_iter()
        .enumerate()
        {
            let task = db
                .enqueue_request(
                    &actor,
                    &EnqueueRequest {
                        input: "private input marker",
                        shared: false,
                        approval: false,
                        key: &format!("no-progress-{index}"),
                        execution: &Execution::Agent,
                        agent_id: Some(agent_id),
                        session_id: None,
                        channel_id: None,
                    },
                )
                .unwrap();
            tasks.push((task.id, agent_id));
        }
        for (index, (task_id, _)) in tasks.iter().enumerate().take(5) {
            db.conn
                .execute(
                    "UPDATE tasks SET state='completed',output=?1 WHERE id=?2",
                    params![
                        format!("private output marker {index}"),
                        task_id.to_string()
                    ],
                )
                .unwrap();
            let run_events = if index == 4 { 2 } else { 3 };
            for event_index in 0..run_events {
                db.conn
                    .execute(
                        "INSERT INTO events(task_id,kind,data) VALUES(?1,'running',?2)",
                        params![
                            task_id.to_string(),
                            format!("private event marker {event_index}")
                        ],
                    )
                    .unwrap();
            }
            db.conn
                .execute(
                    "INSERT INTO events(task_id,kind,data) VALUES(?1,'completed','')",
                    [task_id.to_string()],
                )
                .unwrap();
        }

        let schema_id = botbook_core::Uuid::new_v4();
        db.conn
            .execute(
                "INSERT INTO task_result_schemas(id,collection,definition_json,revision,created_by,updated_at) VALUES(?1,'no-progress-control','{}',1,?2,?3)",
                params![schema_id.to_string(), actor.user_id.to_string(), now().unwrap()],
            )
            .unwrap();
        db.conn
            .execute(
                "INSERT INTO task_result_submissions(task_id,schema_id,natural_key,value_json,document_revision,created_at) VALUES(?1,?2,'result-key','\"private result marker\"',1,?3)",
                params![tasks[2].0.to_string(), schema_id.to_string(), now().unwrap()],
            )
            .unwrap();

        let room = db
            .create_group_room(&actor, "no-progress-room", &[agent_a.id, agent_b.id])
            .unwrap();
        let artifact_marker = "a".repeat(64);
        db.conn
            .execute(
                "INSERT INTO artifact_task_transfers(sha256,size_bytes,sender_task_id,sender_agent_id,recipient_task_id,recipient_agent_id,room_id,granted_by,created_at) VALUES(?1,1,?2,?3,?4,?5,?6,?7,?8)",
                params![artifact_marker, tasks[3].0.to_string(), agent_a.id.to_string(), tasks[5].0.to_string(), agent_b.id.to_string(), room.id.to_string(), actor.user_id.to_string(), now().unwrap()],
            )
            .unwrap();

        let audit_before_report = db.verify_audit().unwrap();
        let task_states_before: Vec<_> = tasks
            .iter()
            .map(|(id, _)| db.task(&actor, *id).unwrap().state)
            .collect();
        let report = db.inefficiency_report(&actor).unwrap();
        let signal = report
            .signals
            .iter()
            .find(|item| matches!(item.kind, InefficiencySignalKind::NoProgress))
            .unwrap();
        assert_eq!(
            signal.basis,
            InefficiencySignalBasis::RepeatedRunsWithoutStructuredOutcome
        );
        assert_eq!(signal.count, 2);
        assert!(signal.task_ids.contains(&tasks[0].0));
        assert!(signal.task_ids.contains(&tasks[1].0));
        assert!(!signal.task_ids.contains(&tasks[2].0));
        assert!(!signal.task_ids.contains(&tasks[3].0));
        assert!(!signal.task_ids.contains(&tasks[4].0));
        let response = serde_json::to_string(&report).unwrap();
        assert!(!response.contains("private input marker"));
        assert!(!response.contains("private output marker"));
        assert!(!response.contains("private event marker"));
        assert!(!response.contains("private result marker"));
        assert!(!response.contains(&artifact_marker));
        assert!(response.contains("\"basis\":\"repeated_runs_without_structured_outcome\""));
        let task_states_after: Vec<_> = tasks
            .iter()
            .map(|(id, _)| db.task(&actor, *id).unwrap().state)
            .collect();
        assert_eq!(task_states_after, task_states_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before_report);

        let plan: String = db
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT kind FROM events INDEXED BY events_task WHERE task_id=?1 ORDER BY id DESC LIMIT ?2",
                params![tasks[0].0.to_string(), MAX_RECENT_PROGRESS_EVENTS],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("events_task"));
    }
}
