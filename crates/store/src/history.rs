//! Everything one agent has been asked and answered, readable as one file and searchable when the
//! agent asks for an earlier conversation. It is rendered from the task records, which stay when a
//! session expires.
use super::{OrgStore, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::params;

const MAX_EXCHANGES: i64 = 2000;
const SEARCHED: i64 = 500;
const RECALL: usize = 5;
const RECALL_CHARS: usize = 7_000;

struct Exchange {
    task: String,
    created_at: i64,
    session: Option<i64>,
    from_person: bool,
    input: String,
    answer: String,
}

fn clipped(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// UTC `YYYY-MM-DD HH:MM` of a Unix time, without a date library.
fn stamp(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60
    )
}

impl OrgStore {
    /// Newest first. `owner` limits the result to one person's tasks.
    fn exchanges(&self, agent: Uuid, owner: Option<Uuid>, limit: i64) -> Result<Vec<Exchange>> {
        let mut statement = self
            .conn
            .prepare("SELECT t.created_at,s.number,t.from_person,t.input,t.output,t.id FROM tasks t LEFT JOIN sessions s ON s.id=t.session_id WHERE t.agent_id=?1 AND t.state='completed' AND t.output IS NOT NULL AND NOT (trim(t.output,' `.'||char(10))='BOTBOOK_NOTHING' AND EXISTS(SELECT 1 FROM scheduled_agent_occurrences o JOIN scheduled_agent_tasks p ON p.id=o.schedule_id WHERE o.task_id=t.id AND p.proactive_level IS NOT NULL)) AND (?2 IS NULL OR t.created_by=?2) ORDER BY t.enqueue_seq DESC LIMIT ?3")
            .map_err(storage)?;
        let rows = statement
            .query_map(
                params![agent.to_string(), owner.map(|id| id.to_string()), limit],
                |r| {
                    Ok(Exchange {
                        created_at: r.get(0)?,
                        session: r.get(1)?,
                        from_person: r.get(2)?,
                        input: r.get(3)?,
                        answer: r.get(4)?,
                        task: r.get(5)?,
                    })
                },
            )
            .map_err(storage)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)
    }

    /// The agent's history as Markdown, oldest first. Administrators get every conversation,
    /// everyone else only their own.
    pub fn agent_history_markdown(&self, actor: &Principal, agent: Uuid) -> Result<String> {
        actor.read(false)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let name: String = tx
            .query_row(
                "SELECT name FROM agents WHERE id=?1",
                [agent.to_string()],
                |r| r.get(0),
            )
            .map_err(|_| Error::NotFound)?;
        let owner = actor.admin().is_err().then_some(actor.user_id);
        let mut exchanges = self.exchanges(agent, owner, MAX_EXCHANGES)?;
        exchanges.reverse();
        let mut text = format!("# {name}\n\n{} exchanges, times in UTC.\n", exchanges.len());
        for e in exchanges {
            let session = e
                .session
                .map_or_else(String::new, |n| format!(" · session #{n}"));
            let source = if e.from_person {
                "person"
            } else {
                "outside source"
            };
            text.push_str(&format!(
                "\n## {}{session}\n\n**Request ({source}):**\n\n{}\n\n**Answer:**\n\n{}\n",
                stamp(e.created_at),
                e.input,
                e.answer
            ));
        }
        Ok(text)
    }

    /// Earlier exchanges of this task's agent with the same person, best matches for `query`
    /// first, or the latest ones when nothing matches.
    pub fn recall_for_task(&self, task: Uuid, query: &str) -> Result<String> {
        let (agent, owner): (String, String) = self
            .conn
            .query_row(
                "SELECT agent_id,created_by FROM tasks WHERE id=?1",
                [task.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(storage)?;
        let words: Vec<String> = query
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '#')
            .filter(|w| w.chars().count() > 1)
            .map(str::to_owned)
            .collect();
        let trusted = !self.task_is_untrusted(task)?;
        let mut earlier =
            self.exchanges(super::uuid(agent)?, Some(super::uuid(owner)?), SEARCHED)?;
        if trusted {
            let mut kept = Vec::with_capacity(earlier.len());
            for exchange in earlier {
                if !self.task_output_is_untrusted(super::uuid(exchange.task.clone())?)? {
                    kept.push(exchange);
                }
            }
            earlier = kept;
        }
        let mut ranked: Vec<(usize, Exchange)> = earlier
            .into_iter()
            .map(|e| {
                let haystack = format!(
                    "#{} {} {}",
                    e.session.unwrap_or(0),
                    e.input.to_lowercase(),
                    e.answer.to_lowercase()
                );
                (words.iter().filter(|w| haystack.contains(*w)).count(), e)
            })
            .collect();
        // The sort is stable, so equal scores stay newest first.
        if ranked.iter().any(|(score, _)| *score > 0) {
            ranked.retain(|(score, _)| *score > 0);
            ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        }
        let each = RECALL_CHARS / RECALL / 2;
        Ok(ranked
            .into_iter()
            .take(RECALL)
            .map(|(_, e)| {
                format!(
                    "[{}] asked: {}\nanswered: {}",
                    stamp(e.created_at),
                    clipped(&e.input, each),
                    clipped(&e.answer, each)
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{EnqueueRequest, Execution};

    #[test]
    fn history_is_rendered_and_recalled_by_words() {
        assert_eq!(stamp(0), "1970-01-01 00:00");
        assert_eq!(stamp(1_796_121_457), "2026-12-01 10:37");
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let agent = org.agents(&owner).unwrap()[0].id;
        let mut last = None;
        for (key, input, output) in [
            ("a", "plan the autumn campaign", "campaign plan ready"),
            ("b", "count invoices", "twelve"),
            ("c", "hello", "hi"),
        ] {
            let task = org
                .enqueue_from_person(
                    &owner,
                    &EnqueueRequest {
                        input,
                        shared: false,
                        approval: false,
                        key,
                        execution: &Execution::Mock,
                        agent_id: Some(agent),
                        session_id: None,
                        channel_id: None,
                    },
                    false,
                )
                .unwrap();
            org.claim().unwrap().unwrap();
            org.complete(task.id, output).unwrap();
            last = Some(task.id);
        }
        let file = org.agent_history_markdown(&owner, agent).unwrap();
        assert!(file.find("autumn campaign").unwrap() < file.find("count invoices").unwrap());
        let found = org.recall_for_task(last.unwrap(), "Campaign").unwrap();
        assert!(found.contains("campaign plan ready") && !found.contains("twelve"));
        let latest = org.recall_for_task(last.unwrap(), "zzz").unwrap();
        assert!(latest.contains("twelve"));
    }
}
