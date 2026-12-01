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
        tx.execute(
            "UPDATE agents SET name=name||' ~'||substr(id,1,8) WHERE id=?1",
            [&id],
        )
        .map_err(storage)?;
        for table in [
            "organization_department_members",
            "user_agent_access",
            "agent_account_rules",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE agent_id=?1"), [&id])
                .map_err(storage)?;
        }
        audit(&tx, &actor.user_id.to_string(), "agent.removed", &id)?;
        tx.commit().map_err(storage)
    }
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
}
