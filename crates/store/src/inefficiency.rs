//! Bounded, read-only F2 inefficiency observations. Task content never leaves this module.
use super::{OrgStore, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result,
    inefficiency::{InefficiencyReport, InefficiencySignal, InefficiencySignalKind},
};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Transaction, params};
use sha2::Sha256;
use std::collections::BTreeMap;

const WINDOW_SECONDS: i64 = 7 * 24 * 60 * 60;
const MAX_SAMPLE: i64 = 200;
const MAX_INPUT_BYTES: usize = 2048;
const MAX_MESSAGE_BYTES: usize = 2048;
const MAX_SIGNAL_GROUPS: usize = 10;
const MAX_TASK_IDS_PER_SIGNAL: usize = 8;
const NEAR_IDENTICAL_PERCENT: usize = 82;
const USAGE_OUTLIER_MULTIPLIER: u128 = 4;
const MIN_USAGE_PEER_TASKS: usize = 3;
type HmacSha256 = Hmac<Sha256>;

struct AgentMessageSample {
    message_id: String,
    reply_to: Option<String>,
    room_id: String,
    root_message_id: String,
    agent_id: botbook_core::Uuid,
    task_id: botbook_core::Uuid,
    content: String,
    content_bytes: i64,
}

struct UsageProgressSample {
    agent_id: botbook_core::Uuid,
    task_id: botbook_core::Uuid,
    tokens_per_kib_output: u128,
}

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
        let (messages, oversized_messages, message_truncated) =
            sampled_agent_messages(&tx, start, end)?;
        let usage_progress = sampled_usage_progress(&tx, start, end)?;
        let repeated_failed_attempts = repeated_failed_attempt_no_progress(&tx, start, end)?;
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
        signals.extend(near_identical_message_signals(&messages));
        signals.extend(ping_pong_signals(&messages));
        signals.extend(poor_usage_to_progress_signals(usage_progress));
        signals.extend(repeated_failed_attempts);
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
            sample_truncated: truncated || message_truncated,
            oversized_inputs_skipped: oversized,
            oversized_messages_skipped: oversized_messages,
            signals,
        })
    }
}

fn sampled_agent_messages(
    tx: &Transaction<'_>,
    start: i64,
    end: i64,
) -> Result<(Vec<AgentMessageSample>, u32, bool)> {
    let mut statement = tx
        .prepare(
            "WITH sampled_tasks AS (
                 SELECT id,agent_id FROM tasks
                 WHERE created_at>=?1 AND created_at<=?2 AND agent_id IS NOT NULL
                 ORDER BY created_at DESC,id DESC LIMIT ?3
             ), bounded_messages AS (
                 SELECT m.id,m.reply_to,m.room_id,m.root_message_id,m.sequence,m.agent_id,m.task_id,
                        CASE WHEN length(CAST(m.content AS BLOB))<=?4 THEN m.content ELSE '' END AS content,
                        length(CAST(m.content AS BLOB)) AS content_bytes,m.created_at
                 FROM collaboration_messages m
                 JOIN sampled_tasks t ON t.id=m.task_id AND t.agent_id=m.agent_id
                 WHERE m.author_kind='agent' AND m.created_at>=?1 AND m.created_at<=?2
                 ORDER BY m.created_at DESC,m.sequence DESC LIMIT ?5
             )
             SELECT id,reply_to,room_id,root_message_id,agent_id,task_id,content,content_bytes
             FROM bounded_messages ORDER BY room_id,root_message_id,sequence",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map(
            params![
                start,
                end,
                MAX_SAMPLE,
                MAX_MESSAGE_BYTES as i64,
                MAX_SAMPLE + 1
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            },
        )
        .map_err(storage)?;
    let mut messages = Vec::with_capacity(MAX_SAMPLE as usize);
    let mut oversized = 0_u32;
    let mut truncated = false;
    for row in rows {
        if messages.len() == MAX_SAMPLE as usize {
            truncated = true;
            break;
        }
        let (
            message_id,
            reply_to,
            room_id,
            root_message_id,
            agent_id,
            task_id,
            content,
            content_bytes,
        ) = row.map_err(storage)?;
        if usize::try_from(content_bytes).map_or(true, |n| n > MAX_MESSAGE_BYTES) {
            oversized = oversized.saturating_add(1);
        }
        messages.push(AgentMessageSample {
            message_id,
            reply_to,
            room_id,
            root_message_id,
            agent_id: uuid(agent_id)?,
            task_id: uuid(task_id)?,
            content,
            content_bytes,
        });
    }
    Ok((messages, oversized, truncated))
}

fn sampled_usage_progress(
    tx: &Transaction<'_>,
    start: i64,
    end: i64,
) -> Result<Vec<UsageProgressSample>> {
    let mut statement = tx
        .prepare(
            "WITH sampled_tasks AS (
                 SELECT id,agent_id,output FROM tasks
                 WHERE created_at>=?1 AND created_at<=?2 AND state='completed'
                   AND agent_id IS NOT NULL AND output IS NOT NULL
                   AND length(CAST(output AS BLOB))>0
                 ORDER BY created_at DESC,id DESC LIMIT ?3
             )
             SELECT t.id,t.agent_id,length(CAST(t.output AS BLOB)),e.input_tokens,e.output_tokens
             FROM sampled_tasks t JOIN execution_attempts e ON e.task_id=t.id
             WHERE e.measurement='provider_reported'
               AND e.input_tokens IS NOT NULL AND e.output_tokens IS NOT NULL
               AND (SELECT COUNT(*) FROM execution_attempts all_attempts
                    WHERE all_attempts.task_id=t.id)=1",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map(params![start, end, MAX_SAMPLE], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(storage)?;
    let mut samples = Vec::new();
    for row in rows {
        let (task_id, agent_id, output_bytes, input_tokens, output_tokens) =
            row.map_err(storage)?;
        let output_bytes = u128::try_from(output_bytes).map_err(storage)?;
        let tokens = u128::try_from(input_tokens)
            .map_err(storage)?
            .checked_add(u128::try_from(output_tokens).map_err(storage)?)
            .ok_or(Error::Storage)?;
        let tokens_per_kib_output = tokens
            .checked_mul(1024)
            .and_then(|value| value.checked_div(output_bytes))
            .ok_or(Error::Storage)?;
        samples.push(UsageProgressSample {
            agent_id: uuid(agent_id)?,
            task_id: uuid(task_id)?,
            tokens_per_kib_output,
        });
    }
    Ok(samples)
}

fn repeated_failed_attempt_no_progress(
    tx: &Transaction<'_>,
    start: i64,
    end: i64,
) -> Result<Vec<InefficiencySignal>> {
    let mut statement = tx
        .prepare(
            "WITH sampled_tasks AS (
                 SELECT id,agent_id FROM tasks
                 WHERE created_at>=?1 AND created_at<=?2 AND state='failed'
                   AND agent_id IS NOT NULL AND (output IS NULL OR length(CAST(output AS BLOB))=0)
                 ORDER BY created_at DESC,id DESC LIMIT ?3
             )
             SELECT t.agent_id,t.id
             FROM sampled_tasks t JOIN execution_attempts e ON e.task_id=t.id
             WHERE e.state='failed' AND e.measurement='provider_reported'
             GROUP BY t.agent_id,t.id,e.driver_kind,e.input_tokens,e.cached_input_tokens,e.output_tokens
             HAVING COUNT(*)>=3
                AND COUNT(*)=(SELECT COUNT(*) FROM execution_attempts all_attempts
                              WHERE all_attempts.task_id=t.id)
             ORDER BY t.agent_id,t.id",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map(params![start, end, MAX_SAMPLE], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(storage)?;
    let mut by_agent: BTreeMap<String, Vec<botbook_core::Uuid>> = BTreeMap::new();
    for row in rows {
        let (agent_id, task_id) = row.map_err(storage)?;
        by_agent.entry(agent_id).or_default().push(uuid(task_id)?);
    }
    Ok(by_agent
        .into_values()
        .map(|task_ids| signal(InefficiencySignalKind::NoProgress, task_ids))
        .collect())
}

fn normalized_message(content: &str) -> String {
    content
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn character_trigrams(value: &str) -> Vec<[char; 3]> {
    let chars: Vec<char> = value.chars().collect();
    let mut trigrams: Vec<[char; 3]> = chars
        .windows(3)
        .map(|window| [window[0], window[1], window[2]])
        .collect();
    trigrams.sort_unstable();
    trigrams.dedup();
    trigrams
}

fn near_identical(left: &[[char; 3]], right: &[[char; 3]]) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    let (mut left_index, mut right_index, mut intersection) = (0, 0, 0_usize);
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
    intersection.saturating_mul(100) >= union.saturating_mul(NEAR_IDENTICAL_PERCENT)
}

fn near_identical_message_signals(messages: &[AgentMessageSample]) -> Vec<InefficiencySignal> {
    let mut by_author: BTreeMap<(String, String), BTreeMap<String, Vec<botbook_core::Uuid>>> =
        BTreeMap::new();
    for message in messages {
        if usize::try_from(message.content_bytes).map_or(true, |n| n > MAX_MESSAGE_BYTES) {
            continue;
        }
        let normalized = normalized_message(&message.content);
        if normalized.chars().count() < 24 {
            continue;
        }
        by_author
            .entry((message.room_id.clone(), message.agent_id.to_string()))
            .or_default()
            .entry(normalized)
            .or_default()
            .push(message.task_id);
    }

    let mut signals = Vec::new();
    for messages_by_text in by_author.into_values() {
        let phrases: Vec<_> = messages_by_text.into_iter().collect();
        let trigrams: Vec<_> = phrases
            .iter()
            .map(|(text, _)| character_trigrams(text))
            .collect();
        let mut visited = vec![false; phrases.len()];
        for seed in 0..phrases.len() {
            if visited[seed] {
                continue;
            }
            visited[seed] = true;
            let mut component = vec![seed];
            for candidate in 0..phrases.len() {
                if !visited[candidate] && near_identical(&trigrams[seed], &trigrams[candidate]) {
                    visited[candidate] = true;
                    component.push(candidate);
                }
            }
            let mut ids = BTreeMap::new();
            for index in component {
                for id in &phrases[index].1 {
                    ids.insert(id.to_string(), *id);
                }
            }
            if ids.len() > 1 {
                signals.push(signal(
                    InefficiencySignalKind::NearIdenticalMessage,
                    ids.into_values().collect(),
                ));
            }
        }
    }
    signals
}

fn ping_pong_signals(messages: &[AgentMessageSample]) -> Vec<InefficiencySignal> {
    let mut threads: BTreeMap<(String, String), Vec<&AgentMessageSample>> = BTreeMap::new();
    for message in messages {
        threads
            .entry((message.room_id.clone(), message.root_message_id.clone()))
            .or_default()
            .push(message);
    }
    let mut signals = Vec::new();
    for thread in threads.into_values() {
        let mut ids = BTreeMap::new();
        for window in thread.windows(4) {
            let a = window[0].agent_id;
            let b = window[1].agent_id;
            if a != b
                && window[2].agent_id == a
                && window[3].agent_id == b
                && window[1].reply_to.as_deref() == Some(window[0].message_id.as_str())
                && window[2].reply_to.as_deref() == Some(window[1].message_id.as_str())
                && window[3].reply_to.as_deref() == Some(window[2].message_id.as_str())
            {
                for message in window {
                    ids.insert(message.task_id.to_string(), message.task_id);
                }
            }
        }
        if !ids.is_empty() {
            signals.push(signal(
                InefficiencySignalKind::PingPong,
                ids.into_values().collect(),
            ));
        }
    }
    signals
}

fn poor_usage_to_progress_signals(samples: Vec<UsageProgressSample>) -> Vec<InefficiencySignal> {
    let mut by_agent: BTreeMap<String, Vec<UsageProgressSample>> = BTreeMap::new();
    for sample in samples {
        by_agent
            .entry(sample.agent_id.to_string())
            .or_default()
            .push(sample);
    }
    let mut signals = Vec::new();
    for mut samples in by_agent.into_values() {
        if samples.len() < MIN_USAGE_PEER_TASKS {
            continue;
        }
        samples.sort_by(|left, right| {
            left.tokens_per_kib_output
                .cmp(&right.tokens_per_kib_output)
                .then_with(|| left.task_id.to_string().cmp(&right.task_id.to_string()))
        });
        let peer_median = samples[samples.len() / 2].tokens_per_kib_output;
        let threshold = peer_median.saturating_mul(USAGE_OUTLIER_MULTIPLIER);
        let outliers = samples
            .into_iter()
            .filter(|sample| sample.tokens_per_kib_output > threshold)
            .map(|sample| sample.task_id)
            .collect::<Vec<_>>();
        if !outliers.is_empty() {
            signals.push(signal(
                InefficiencySignalKind::PoorUsageToProgress,
                outliers,
            ));
        }
    }
    signals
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
    use crate::{OrgStore, Store};
    use botbook_core::{DriverKind, Error, Principal, Secret, Uuid};

    fn organization_room(db: &OrgStore) -> Uuid {
        let id: String = db
            .conn
            .query_row(
                "SELECT id FROM collaboration_rooms WHERE kind='organization'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        Uuid::parse_str(&id).unwrap()
    }

    fn agent_message_task(
        db: &mut OrgStore,
        actor: &Principal,
        agent_profile: (Uuid, Uuid),
        key: &str,
        prompt: &str,
        content: &str,
        reply_to: Option<Uuid>,
    ) -> (Uuid, Uuid) {
        let task = db.enqueue(actor, prompt, false, false, key).unwrap();
        db.conn
            .execute(
                "UPDATE tasks SET agent_id=?1,profile_id=?2 WHERE id=?3",
                params![
                    agent_profile.0.to_string(),
                    agent_profile.1.to_string(),
                    task.id.to_string()
                ],
            )
            .unwrap();
        let claimed = db.claim().unwrap().unwrap();
        assert_eq!(claimed.id, task.id);
        let room_id = organization_room(db);
        let message = db
            .post_agent_message(task.id, room_id, key, content, reply_to)
            .unwrap();
        db.complete(task.id, content).unwrap();
        (task.id, message.id)
    }

    fn completed_usage_task(
        db: &mut OrgStore,
        actor: &Principal,
        agent_id: Uuid,
        profile_id: Uuid,
        key: &str,
        output: &str,
        usage: Option<(i64, i64)>,
    ) -> Uuid {
        let task = db
            .enqueue(actor, &format!("synthetic prompt {key}"), false, false, key)
            .unwrap();
        db.conn
            .execute(
                "UPDATE tasks SET agent_id=?1,profile_id=?2,state='completed',output=?3 WHERE id=?4",
                params![agent_id.to_string(), profile_id.to_string(), output, task.id.to_string()],
            )
            .unwrap();
        let (measurement, input, output_tokens) = match usage {
            Some((input, output)) => ("provider_reported", Some(input), Some(output)),
            None => ("unavailable", None, None),
        };
        let started = now().unwrap();
        db.conn
            .execute(
                "INSERT INTO execution_attempts(
                     id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,
                     measurement,input_tokens,cached_input_tokens,output_tokens
                 ) VALUES(?1,?2,?3,?4,'codex_cli','completed',?5,?6,?7,?8,?9,?10)",
                params![
                    Uuid::new_v4().to_string(),
                    task.id.to_string(),
                    agent_id.to_string(),
                    profile_id.to_string(),
                    started,
                    started + 1,
                    measurement,
                    input,
                    input.map(|_| 0_i64),
                    output_tokens
                ],
            )
            .unwrap();
        task.id
    }

    fn failed_attempt_task(
        db: &mut OrgStore,
        actor: &Principal,
        agent_id: Uuid,
        profile_id: Uuid,
        key: &str,
        usage: &[(i64, i64)],
    ) -> Uuid {
        let task = db
            .enqueue(
                actor,
                &format!("private no-progress prompt {key}"),
                false,
                false,
                key,
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE tasks SET agent_id=?1,profile_id=?2,state='failed',error_key='driver_unavailable' WHERE id=?3",
                params![agent_id.to_string(), profile_id.to_string(), task.id.to_string()],
            )
            .unwrap();
        let started = now().unwrap();
        for (index, (input_tokens, output_tokens)) in usage.iter().enumerate() {
            let attempt_started = started + i64::try_from(index).unwrap() * 2;
            db.conn
                .execute(
                    "INSERT INTO execution_attempts(
                         id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,
                         measurement,input_tokens,cached_input_tokens,output_tokens
                     ) VALUES(?1,?2,?3,?4,'codex_cli','failed',?5,?6,'provider_reported',?7,0,?8)",
                    params![
                        Uuid::new_v4().to_string(),
                        task.id.to_string(),
                        agent_id.to_string(),
                        profile_id.to_string(),
                        attempt_started,
                        attempt_started + 1,
                        input_tokens,
                        output_tokens
                    ],
                )
                .unwrap();
        }
        task.id
    }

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
    fn no_progress_flags_repeated_identical_failed_attempts_without_content_or_actions() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let agent = db.agents(&actor).unwrap()[0].clone();
        let stable = failed_attempt_task(
            &mut db,
            &actor,
            agent.id,
            agent.profile_id,
            "same-failed-fingerprint",
            &[(80, 12), (80, 12), (80, 12)],
        );
        let changing = failed_attempt_task(
            &mut db,
            &actor,
            agent.id,
            agent.profile_id,
            "changing-failed-fingerprint",
            &[(80, 12), (90, 12), (100, 12)],
        );
        let too_few = failed_attempt_task(
            &mut db,
            &actor,
            agent.id,
            agent.profile_id,
            "two-failed-attempts",
            &[(80, 12), (80, 12)],
        );

        let states_before: Vec<String> = [stable, changing, too_few]
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        let event_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let audit_before = db.verify_audit().unwrap();
        let report = db.inefficiency_report(&actor).unwrap();
        let no_progress = report
            .signals
            .iter()
            .find(|signal| signal.kind == InefficiencySignalKind::NoProgress)
            .expect("stable repeated failed attempts should be reported");
        assert_eq!(no_progress.count, 1);
        assert_eq!(no_progress.task_ids, vec![stable]);
        let serialized = serde_json::to_string(&report).unwrap();
        assert!(!serialized.contains("private no-progress prompt"));
        let states_after: Vec<String> = [stable, changing, too_few]
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        assert_eq!(states_after, states_before);
        let event_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(event_count_after, event_count_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before);
    }

    #[test]
    fn inefficiency_flags_synthetic_repeating_agent_without_stopping() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let agent = db.agents(&actor).unwrap()[0].clone();
        let agent_record_before: (String, String) = db
            .conn
            .query_row(
                "SELECT name,profile_id FROM agents WHERE id=?1",
                [agent.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        let first = db
            .enqueue(
                &actor,
                "Repeat the deployment status",
                false,
                false,
                "repeat-agent-1",
            )
            .unwrap();
        let second = db
            .enqueue(
                &actor,
                " REPEAT   the deployment status ",
                false,
                false,
                "repeat-agent-2",
            )
            .unwrap();
        for task in [first.id, second.id] {
            db.conn
                .execute(
                    "UPDATE tasks SET agent_id=?1,profile_id=?2 WHERE id=?3",
                    params![
                        agent.id.to_string(),
                        agent.profile_id.to_string(),
                        task.to_string()
                    ],
                )
                .unwrap();
        }

        let audit_before = db.verify_audit().unwrap();
        let event_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let report = db.inefficiency_report(&actor).unwrap();
        let signal = report
            .signals
            .iter()
            .find(|signal| signal.kind == InefficiencySignalKind::RepeatedInput)
            .expect("normalized repeated agent input should be flagged");
        assert_eq!(signal.count, 2);
        assert!(signal.task_ids.contains(&first.id));
        assert!(signal.task_ids.contains(&second.id));

        // This detector is read-only: it records no warning/action event, and leaves
        // both queued agent tasks available for ordinary execution.
        for task in [first.id, second.id] {
            let state: String = db
                .conn
                .query_row(
                    "SELECT state FROM tasks WHERE id=?1 AND agent_id=?2",
                    params![task.to_string(), agent.id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(state, "queued");
        }
        let event_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(event_count_after, event_count_before);
        let agent_record_after: (String, String) = db
            .conn
            .query_row(
                "SELECT name,profile_id FROM agents WHERE id=?1",
                [agent.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(agent_record_after, agent_record_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before);
    }

    #[test]
    fn near_identical_agent_messages_are_reported_without_content() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let agent = db.agents(&actor).unwrap()[0].clone();
        let messages = [
            "Deployment status is being checked for the primary web service now.",
            "Deployment status is being checked for the primary web service soon.",
            "Deployment status is being checked for the primary web service today.",
        ];
        let mut task_ids = Vec::new();
        for (index, message) in messages.iter().enumerate() {
            let (task_id, _) = agent_message_task(
                &mut db,
                &actor,
                (agent.id, agent.profile_id),
                &format!("near-identical-{index}"),
                &format!("unique prompt {index}"),
                message,
                None,
            );
            task_ids.push(task_id);
        }
        let (oversized_task, _) = agent_message_task(
            &mut db,
            &actor,
            (agent.id, agent.profile_id),
            "oversized-message",
            "oversized prompt",
            &"private message sentinel ".repeat(100),
            None,
        );
        task_ids.push(oversized_task);

        let states_before: Vec<String> = task_ids
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();

        let audit_before = db.verify_audit().unwrap();
        let event_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let report = db.inefficiency_report(&actor).unwrap();
        let similar = report
            .signals
            .iter()
            .find(|signal| signal.kind == InefficiencySignalKind::NearIdenticalMessage)
            .expect("similar agent messages should be reported");
        assert_eq!(similar.count, 3);
        for task in task_ids.iter().take(messages.len()) {
            assert!(similar.task_ids.contains(task));
        }
        assert_eq!(report.oversized_messages_skipped, 1);
        let serialized = serde_json::to_string(&report).unwrap();
        assert!(!serialized.contains("Deployment status"));
        assert!(!serialized.contains("private message sentinel"));
        let states_after: Vec<String> = task_ids
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        assert_eq!(states_after, states_before);
        let event_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(event_count_after, event_count_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before);
    }

    #[test]
    fn ping_pong_thread_is_reported_without_changing_task_state() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let lead = db.agents(&actor).unwrap()[0].clone();
        let second = db
            .create_agent(&actor, "ping-pong-agent", lead.profile_id)
            .unwrap();
        let turns = [
            (lead.id, "First distinct diagnostic from agent alpha."),
            (second.id, "Second independent review from agent bravo."),
            (lead.id, "Third separate verification by agent alpha."),
            (second.id, "Fourth unrelated confirmation from agent bravo."),
        ];
        let mut previous = None;
        let mut task_ids = Vec::new();
        for (index, (agent_id, message)) in turns.iter().enumerate() {
            let (task_id, message_id) = agent_message_task(
                &mut db,
                &actor,
                (*agent_id, lead.profile_id),
                &format!("ping-pong-{index}"),
                &format!("distinct turn request {index}"),
                message,
                previous,
            );
            task_ids.push(task_id);
            previous = Some(message_id);
        }

        let states_before: Vec<String> = task_ids
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        let audit_before = db.verify_audit().unwrap();
        let event_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let report = db.inefficiency_report(&actor).unwrap();
        let ping_pong = report
            .signals
            .iter()
            .find(|signal| signal.kind == InefficiencySignalKind::PingPong)
            .expect("four alternating agent replies should be reported");
        assert_eq!(ping_pong.count, 4);
        assert!(
            task_ids
                .iter()
                .all(|task| ping_pong.task_ids.contains(task))
        );
        let states_after: Vec<String> = task_ids
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        assert_eq!(states_after, states_before);
        let event_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(event_count_after, event_count_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before);
    }

    #[test]
    fn poor_usage_to_progress_flags_only_relative_provider_reported_outliers() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(&actor, "usage-ratio-codex", DriverKind::CodexCli, false)
            .unwrap();
        let agent = db
            .create_agent(&actor, "usage-ratio-agent", profile.id)
            .unwrap();
        let output = "x".repeat(100);
        let first = completed_usage_task(
            &mut db,
            &actor,
            agent.id,
            profile.id,
            "usage-peer-a",
            &output,
            Some((500, 100)),
        );
        let second = completed_usage_task(
            &mut db,
            &actor,
            agent.id,
            profile.id,
            "usage-peer-b",
            &output,
            Some((500, 100)),
        );
        let outlier = completed_usage_task(
            &mut db,
            &actor,
            agent.id,
            profile.id,
            "usage-outlier",
            &output,
            Some((10_000, 100)),
        );
        let unmeasured = completed_usage_task(
            &mut db,
            &actor,
            agent.id,
            profile.id,
            "usage-unmeasured",
            &output,
            None,
        );

        let task_ids = [first, second, outlier, unmeasured];
        let states_before: Vec<String> = task_ids
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        let audit_before = db.verify_audit().unwrap();
        let event_count_before: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let report = db.inefficiency_report(&actor).unwrap();
        let poor_usage = report
            .signals
            .iter()
            .find(|signal| signal.kind == InefficiencySignalKind::PoorUsageToProgress)
            .expect("relative high usage per completed output should be reported");
        assert_eq!(poor_usage.count, 1);
        assert!(poor_usage.task_ids.contains(&outlier));
        assert!(!poor_usage.task_ids.contains(&first));
        assert!(!poor_usage.task_ids.contains(&second));
        assert!(!poor_usage.task_ids.contains(&unmeasured));
        let states_after: Vec<String> = task_ids
            .iter()
            .map(|task| {
                db.conn
                    .query_row(
                        "SELECT state FROM tasks WHERE id=?1",
                        [task.to_string()],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        assert_eq!(states_after, states_before);
        let event_count_after: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(event_count_after, event_count_before);
        assert_eq!(db.verify_audit().unwrap(), audit_before);
        let serialized = serde_json::to_string(&report).unwrap();
        assert!(!serialized.contains(&output));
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
