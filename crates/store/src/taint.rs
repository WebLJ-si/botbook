//! Where a task's content came from. Mail, webhooks, bridges, chat channels and anything whose
//! origin is not known are outside content: such a run gets no web, vaults, skills or task tools.
//! The mark follows reply chains, inter-agent requests and agent answers, and fails closed.
use super::{OrgStore, storage, uuid};
use botbook_core::{Principal, Result, Uuid, collaboration::WebAccess};
use rusqlite::{Connection, OptionalExtension};
use std::collections::HashSet;

use super::ui_documents::{AgentSettings, UiDocument};

/// Longer chains than this are treated as outside content.
const MAX_CHAIN: usize = 2000;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Node {
    Task(String),
    Message(String),
}

pub(super) fn task_tainted(conn: &Connection, task: &str) -> Result<bool> {
    tainted(conn, Node::Task(task.to_owned()))
}

pub(super) fn message_tainted(conn: &Connection, message: &str) -> Result<bool> {
    tainted(conn, Node::Message(message.to_owned()))
}

fn tainted(conn: &Connection, start: Node) -> Result<bool> {
    let mut seen = HashSet::new();
    let mut open = vec![start];
    while let Some(node) = open.pop() {
        if !seen.insert(node.clone()) {
            continue;
        }
        if seen.len() > MAX_CHAIN {
            return Ok(true);
        }
        match node {
            Node::Task(id) => {
                let row: Option<(bool, bool, bool)> = conn
                    .query_row(
                        "SELECT from_person,
                            EXISTS(SELECT 1 FROM inbound_webhook_tasks WHERE task_id=t.id)
                              OR EXISTS(SELECT 1 FROM inbound_webhook_events WHERE task_id=t.id)
                              OR EXISTS(SELECT 1 FROM mailbox_rule_receipts WHERE task_id=t.id),
                            EXISTS(SELECT 1 FROM scheduled_agent_occurrences WHERE task_id=t.id)
                         FROM tasks t WHERE id=?1",
                        [&id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(storage)?;
                let Some((from_person, external, scheduled)) = row else {
                    return Ok(true);
                };
                if external {
                    return Ok(true);
                }
                let mut known = from_person || scheduled;
                let sender: Option<String> = conn
                    .query_row(
                        "SELECT sender_task_id FROM agent_bus_requests WHERE task_id=?1",
                        [&id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(storage)?;
                if let Some(sender) = sender {
                    known = true;
                    open.push(Node::Task(sender));
                }
                let trigger: Option<(String, String)> = conn
                    .query_row(
                        "SELECT message_id,root_message_id FROM collaboration_dispatch WHERE task_id=?1",
                        [&id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(storage)?;
                if let Some((message, root)) = trigger {
                    known = true;
                    open.extend([Node::Message(message), Node::Message(root)]);
                }
                if !known {
                    return Ok(true);
                }
            }
            Node::Message(id) => {
                let row: Option<(String, Option<String>, String, bool)> = conn
                    .query_row(
                        "SELECT author_key,task_id,root_message_id,
                            EXISTS(SELECT 1 FROM collaboration_mail_message_sources WHERE message_id=m.id)
                              OR EXISTS(SELECT 1 FROM inbound_webhook_events WHERE message_id=m.id)
                              OR EXISTS(SELECT 1 FROM bridge_inbox WHERE room_message_id=m.id)
                         FROM collaboration_messages m WHERE id=?1",
                        [&id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(storage)?;
                let Some((author, task, root, external)) = row else {
                    return Ok(true);
                };
                if external
                    || ["mail:", "webhook:", "bridge:"]
                        .iter()
                        .any(|source| author.starts_with(source))
                {
                    return Ok(true);
                }
                if root != id {
                    open.push(Node::Message(root));
                }
                open.extend(task.map(Node::Task));
            }
        }
    }
    Ok(false)
}

/// Search is on by default. Page reading is not: Botbook cannot guarantee that a fetched address
/// is public, so only an administrator's choice per agent turns it on.
fn web_access(settings: &AgentSettings, agent: Uuid) -> WebAccess {
    if settings.web_off.contains(&agent) {
        WebAccess::Off
    } else if settings.web_fetch.get(&agent) == Some(&true) {
        WebAccess::Full
    } else {
        WebAccess::Search
    }
}

impl OrgStore {
    /// Worker-only: true when the task carries content from outside or of unknown origin.
    pub fn task_is_untrusted(&self, task: Uuid) -> Result<bool> {
        task_tainted(&self.conn, &task.to_string())
    }

    /// Worker-only: what the running task may do on the web.
    pub fn web_access_for_task(&self, task: Uuid) -> Result<WebAccess> {
        if self.task_is_untrusted(task)? {
            return Ok(WebAccess::Off);
        }
        let agent: String = self
            .conn
            .query_row(
                "SELECT agent_id FROM tasks WHERE id=?1",
                [task.to_string()],
                |r| r.get(0),
            )
            .map_err(storage)?;
        let agent = uuid(agent)?;
        Ok(web_access(&self.worker_agent_settings()?, agent))
    }

    /// The agents which may open web pages, as settings and vault assignments stand now.
    pub fn web_fetch_agents(&self, actor: &Principal) -> Result<Vec<Uuid>> {
        let settings = self.ui_document::<AgentSettings>(actor, UiDocument::AgentSettings)?;
        Ok(self
            .agents(actor)?
            .into_iter()
            .filter(|agent| web_access(&settings, agent.id) == WebAccess::Full)
            .map(|agent| agent.id)
            .collect())
    }
}

#[cfg(test)]
mod tests;
