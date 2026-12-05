//! Removing an agent is a deliberate act: the caller repeats its name.
use super::{OrgStore, audit, now, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

impl OrgStore {
    /// Takes an agent out of use. Its history stays; waiting work fails, running work blocks the
    /// removal, and the default agent cannot be removed.
    pub fn remove_agent(&mut self, actor: &Principal, agent: Uuid, confirm: &str) -> Result<()> {
        actor.write()?;
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let id = agent.to_string();
        let name: String = tx
            .query_row(
                "SELECT name FROM agents WHERE id=?1 AND id NOT IN (SELECT agent_id FROM removed_agents)",
                [&id],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if name == "lead" || confirm != name {
            return Err(Error::InvalidInput);
        }
        let running: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE agent_id=?1 AND state='running')",
                [&id],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if running {
            return Err(Error::Conflict);
        }
        let waiting = {
            let mut statement = tx
                .prepare("SELECT id FROM tasks WHERE agent_id=?1 AND state IN ('queued','awaiting_approval')")
                .map_err(storage)?;
            statement
                .query_map([&id], |r| r.get::<_, String>(0))
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        for task in waiting {
            let task = super::uuid(task)?;
            super::bus::fail_request(&tx, task)?;
            tx.execute(
                "UPDATE tasks SET state='failed',error_key='agent_removed' WHERE id=?1",
                [task.to_string()],
            )
            .map_err(storage)?;
            super::event(&tx, task, "failed", "agent_removed")?;
        }
        tx.execute(
            "INSERT INTO removed_agents(agent_id,removed_at,removed_by) VALUES (?1,?2,?3)",
            params![id, now()?, actor.user_id.to_string()],
        )
        .map_err(storage)?;
        // The name becomes free for a new agent.
        super::profiles::retire_name(&tx, &id)?;
        for table in ["organization_department_members", "user_agent_access"] {
            tx.execute(&format!("DELETE FROM {table} WHERE agent_id=?1"), [&id])
                .map_err(storage)?;
        }
        // The limits of an agent which created others keep binding them, so those stay.
        tx.execute(
            "DELETE FROM agent_account_rules WHERE agent_id=?1 AND NOT EXISTS(SELECT 1 FROM lead_delegation_children WHERE lead_agent_id=?1)",
            [&id],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM letta_links WHERE subject_kind='agent' AND subject_id=?1",
            [&id],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM plugin_links WHERE subject_kind='agent' AND subject_id=?1",
            [&id],
        )
        .map_err(storage)?;
        audit(&tx, &actor.user_id.to_string(), "agent.removed", &id)?;
        tx.commit().map_err(storage)
    }

    /// The bin: removed agents, newest first, under the name they had.
    pub fn removed_agents(&self, actor: &Principal) -> Result<Vec<RemovedAgent>> {
        actor.admin()?;
        let mut statement = self
            .conn
            .prepare("SELECT a.id,a.name,r.removed_at FROM removed_agents r JOIN agents a ON a.id=r.agent_id ORDER BY r.removed_at DESC,a.id LIMIT 200")
            .map_err(storage)?;
        let rows = statement
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?))
            })
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        rows.into_iter()
            .map(|(id, name, removed_at)| {
                Ok(RemovedAgent {
                    id: super::uuid(id.clone())?,
                    name: original_name(&name, &id).to_owned(),
                    removed_at,
                })
            })
            .collect()
    }

    /// Brings a removed agent back with its history. Department membership, user access and account
    /// rules were dropped on removal and are set again by hand. The old name returns if it is free.
    pub fn restore_agent(&mut self, actor: &Principal, agent: Uuid) -> Result<()> {
        actor.write()?;
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let id = agent.to_string();
        let name: String = tx
            .query_row(
                "SELECT a.name FROM agents a JOIN removed_agents r ON r.agent_id=a.id WHERE a.id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        let original = original_name(&name, &id).to_owned();
        if super::profiles::live_agents(&tx)? >= botbook_core::MAX_ORGANIZATION_AGENTS {
            return Err(Error::Conflict);
        }
        let taken: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE name=?1 AND id!=?2)",
                params![original, id],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !taken {
            tx.execute(
                "UPDATE agents SET name=?2 WHERE id=?1",
                params![id, original],
            )
            .map_err(storage)?;
        }
        tx.execute("DELETE FROM removed_agents WHERE agent_id=?1", [&id])
            .map_err(storage)?;
        audit(&tx, &actor.user_id.to_string(), "agent.restored", &id)?;
        tx.commit().map_err(storage)
    }
}

#[derive(Debug, Clone)]
pub struct RemovedAgent {
    pub id: Uuid,
    pub name: String,
    pub removed_at: i64,
}

/// Removal appends ` ~` and the first eight characters of the id to free the name.
fn original_name<'a>(name: &'a str, id: &str) -> &'a str {
    let suffix = format!(" ~{}", id.get(..8).unwrap_or(id));
    name.strip_suffix(suffix.as_str()).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use botbook_core::{EnqueueRequest, Error, Execution};

    #[test]
    fn removal_needs_the_name_and_stops_further_work() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let lead = org.agents(&owner).unwrap()[0].clone();
        let helper = org
            .create_agent(&owner, "helper", lead.profile_id)
            .unwrap()
            .id;
        let request = |key| EnqueueRequest {
            input: "work",
            shared: false,
            approval: false,
            key,
            execution: &Execution::Mock,
            agent_id: Some(helper),
            session_id: None,
            channel_id: None,
        };
        let waiting = org.enqueue_request(&owner, &request("one")).unwrap();
        assert!(matches!(
            org.remove_agent(&owner, helper, "Helper"),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            org.remove_agent(&owner, lead.id, &lead.name),
            Err(Error::InvalidInput)
        ));
        org.remove_agent(&owner, helper, "helper").unwrap();
        assert!(org.agents(&owner).unwrap().iter().all(|a| a.id != helper));
        assert_eq!(org.task(&owner, waiting.id).unwrap().state, "failed");
        assert!(matches!(
            org.enqueue_request(&owner, &request("two")),
            Err(Error::NotFound)
        ));
        org.create_agent(&owner, "helper", lead.profile_id).unwrap();
        assert!(org.verify_audit().unwrap() > 0);
    }

    #[test]
    fn a_removed_agent_gets_no_new_or_leftover_work() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let lead = org.agents(&owner).unwrap()[0].clone();
        let helper = org
            .create_agent(&owner, "helper", lead.profile_id)
            .unwrap()
            .id;
        let room = org.create_group_room(&owner, "team", &[helper]).unwrap().id;
        let mut settings = org.proactive_collaboration_policy(&owner).unwrap();
        settings.enabled = true;
        org.set_proactive_collaboration_policy(&owner, &settings)
            .unwrap();
        let leftover = org
            .enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "work",
                    shared: false,
                    approval: false,
                    key: "leftover",
                    execution: &Execution::Mock,
                    agent_id: Some(helper),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        org.remove_agent(&owner, helper, "helper").unwrap();
        // A row which reached the queue after the removal fails at the claim.
        org.conn
            .execute(
                "UPDATE tasks SET state='queued',error_key=NULL WHERE id=?1",
                [leftover.id.to_string()],
            )
            .unwrap();
        assert!(org.claim().unwrap().is_none());
        let failed = org.task(&owner, leftover.id).unwrap();
        assert_eq!(
            (failed.state.as_str(), failed.error.as_deref()),
            ("failed", Some("agent_removed"))
        );
        org.post_human_message(&owner, room, "after", "anyone there?", None)
            .unwrap();
        // The organization greeting may go to the lead; the room of the removed agent stays quiet.
        org.dispatch_collaboration(None).unwrap();
        let given: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM collaboration_dispatch WHERE agent_id=?1",
                [helper.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(given, 0);
    }

    #[test]
    fn a_removed_agent_waits_in_the_bin_and_comes_back() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let lead = org.agents(&owner).unwrap()[0].clone();
        let first = org
            .create_agent(&owner, "writer", lead.profile_id)
            .unwrap()
            .id;
        org.remove_agent(&owner, first, "writer").unwrap();
        let bin = org.removed_agents(&owner).unwrap();
        assert_eq!((bin.len(), bin[0].name.as_str()), (1, "writer"));
        // The name was taken again meanwhile, so the agent returns under its marked name.
        let second = org
            .create_agent(&owner, "writer", lead.profile_id)
            .unwrap()
            .id;
        org.restore_agent(&owner, first).unwrap();
        let names: Vec<_> = org
            .agents(&owner)
            .unwrap()
            .into_iter()
            .map(|a| (a.id, a.name))
            .collect();
        assert!(names.contains(&(second, "writer".to_owned())));
        assert!(
            names
                .iter()
                .any(|(id, name)| *id == first && name.starts_with("writer ~"))
        );
        assert!(org.removed_agents(&owner).unwrap().is_empty());
        assert!(matches!(
            org.restore_agent(&owner, first),
            Err(Error::NotFound)
        ));
        org.remove_agent(&owner, second, "writer").unwrap();
        let third = org.removed_agents(&owner).unwrap()[0].id;
        org.restore_agent(&owner, third).unwrap();
        assert!(
            org.agents(&owner)
                .unwrap()
                .iter()
                .any(|a| a.id == second && a.name == "writer")
        );
    }
}
