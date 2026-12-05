//! Starting over: agents, AI accounts and their work are deleted; people and settings stay.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{Error, Principal, Result, Role, Uuid};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde_json::Value;
use std::{fs, path::Path};

/// Emptied by a fresh start. `collaboration_rooms` keeps the organization room and
/// `token_budget_policies` the organization limit.
const CLEARED: &[&str] = &[
    "account_usage_observations",
    "agent_account_rules",
    "agent_bus_requests",
    "agent_bus_suspensions",
    "agent_collaboration_grants",
    "agent_descriptions",
    "agent_result_schema_assignments",
    "agent_result_schema_links",
    "agent_routes",
    "agent_skills",
    "agents",
    "artifact_task_transfers",
    "bridge_inbox",
    "bridge_outbox",
    "collaboration_chat_questions",
    "collaboration_dispatch",
    "collaboration_mail_message_sources",
    "collaboration_message_owners",
    "collaboration_messages",
    "collaboration_room_members",
    "events",
    "letta_links",
    "execution_attempts",
    "inbound_webhook_events",
    "inbound_webhook_tasks",
    "inbound_webhooks",
    "lead_delegation_children",
    "lead_delegation_permissions",
    "mailbox_rule_receipt_reservations",
    "mailbox_rule_receipts",
    "mailbox_rule_uidvalidity_history",
    "mailbox_rules",
    "organization_department_members",
    "organization_departments",
    "plugin_links",
    "profile_endpoints",
    "profile_token_prices",
    "profiles",
    "remote_artifact_grants",
    "remote_artifact_receipts",
    "remote_desktop_control_grants",
    "remote_desktop_sessions",
    "removed_agents",
    "result_collection_documents",
    "runner_lease_ledger",
    "sandbox_node_bindings",
    "scheduled_agent_occurrences",
    "scheduled_agent_tasks",
    "session_messages",
    "session_numbers",
    "sessions",
    "task_chat_question_suspensions",
    "task_chat_questions",
    "task_result_submissions",
    "task_skill_snapshots",
    "task_tool_calls",
    "tasks",
    "telegram_channels",
    "telegram_deliveries",
    "telegram_inbox",
    "user_agent_access",
    "user_profile_access",
];

/// Left as they are. Every table belongs to one of the two lists, which a test checks.
#[cfg(test)]
const KEPT: &[&str] = &[
    "approved_node_certificates",
    "audit",
    "bridge_receiver_grants",
    "bridge_targets",
    "collaboration_rooms",
    "cross_organization_bridges",
    "diagnostic_grants",
    "diagnostic_target",
    "letta_servers",
    "login_limits",
    "organization",
    "organization_charter",
    "organization_node_binding",
    "plugins",
    "proactive_collaboration_policy",
    "recovery_codes",
    "remote_desktop_nodes",
    "task_result_schemas",
    "token_budget_policies",
    "tokens",
    "trusted_devices",
    "ui_documents",
    "user_access_rules",
    "user_mfa",
    "user_preferences",
    "users",
];

#[derive(Debug)]
pub struct FreshStartReport {
    /// The backup made just before, in the organization's backups folder.
    pub backup: String,
    pub removed_agents: u64,
    pub removed_profiles: u64,
    /// Account folders which could not be deleted from disk.
    pub folders_left: u64,
}

impl OrgStore {
    /// Only the owner, who repeats the organization's name, and only while nothing is running.
    /// A backup of the database is made first. Provider sign-ins are deleted with their accounts
    /// and are not part of any backup.
    pub fn fresh_start(&mut self, actor: &Principal, confirm: &str) -> Result<FreshStartReport> {
        actor.admin()?;
        if actor.role != Role::Owner {
            return Err(Error::Forbidden);
        }
        let name: String = self
            .conn
            .query_row("SELECT name FROM organization", [], |r| r.get(0))
            .map_err(storage)?;
        if confirm != name {
            return Err(Error::InvalidInput);
        }
        require_idle(&self.conn)?;

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(storage)?
            .as_millis();
        let backup = format!("backup-before-fresh-start-{stamp}.sqlite");
        let folder = self.folder.join("backups");
        fs::create_dir_all(&folder).map_err(storage)?;
        self.record_online_backup(actor, &backup)?;
        self.backup(&folder.join(&backup))?;

        // Foreign keys cannot be switched inside a transaction; they are checked before commit.
        self.conn
            .pragma_update(None, "foreign_keys", false)
            .map_err(storage)?;
        let cleared = self.clear_for_fresh_start(actor);
        self.conn
            .pragma_update(None, "foreign_keys", true)
            .map_err(storage)?;
        let (removed_agents, profiles) = cleared?;

        let accounts = self.folder.join("profiles");
        let folders_left = profiles
            .iter()
            .filter(|id| !remove_account_folder(&accounts.join(id.to_string())))
            .count() as u64;
        match fs::remove_file(self.folder.join("agent_activity.json")) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(Error::Storage);
            }
            _ => {}
        }
        Ok(FreshStartReport {
            backup,
            removed_agents,
            removed_profiles: profiles.len() as u64,
            folders_left,
        })
    }

    fn clear_for_fresh_start(&mut self, actor: &Principal) -> Result<(u64, Vec<Uuid>)> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        require_idle(&tx)?;
        let agents: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM agents WHERE id NOT IN (SELECT agent_id FROM removed_agents)",
                [],
                |r| r.get(0),
            )
            .map_err(storage)?;
        let profiles = tx
            .prepare("SELECT id FROM profiles")
            .map_err(storage)?
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?
            .map(|id| uuid(id.map_err(storage)?))
            .collect::<Result<Vec<_>>>()?;
        tx.execute(
            "UPDATE tokens SET revoked=1 WHERE id IN (SELECT service_token_id FROM telegram_channels)",
            [],
        )
        .map_err(storage)?;

        // Some records refuse deletion by trigger. The triggers return within this transaction.
        let triggers = triggers_on(&tx, CLEARED)?;
        for (name, _) in &triggers {
            tx.execute_batch(&format!("DROP TRIGGER \"{name}\""))
                .map_err(storage)?;
        }
        for table in CLEARED {
            tx.execute(&format!("DELETE FROM {table}"), [])
                .map_err(storage)?;
        }
        for statement in [
            "DELETE FROM collaboration_rooms WHERE kind<>'organization'",
            "DELETE FROM token_budget_policies WHERE scope_kind<>'organization'",
            "DELETE FROM ui_documents WHERE key='agent_settings' OR key LIKE 'agent_dashboard:%' OR key LIKE 'setup_builder:%'",
        ] {
            tx.execute(statement, []).map_err(storage)?;
        }
        for (_, sql) in &triggers {
            tx.execute_batch(sql).map_err(storage)?;
        }
        unassign_documents(&tx)?;

        // The same beginning as a new installation.
        let profile = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO profiles(id,kind,subscription_opt_in,name,owner_user_id) VALUES (?1,'mock',0,'default-mock',?2)",
            params![profile, actor.user_id.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "INSERT INTO agents(id,profile_id,name,default_route_selection) VALUES (?1,?2,'lead','cost_aware')",
            params![Uuid::new_v4().to_string(), profile],
        )
        .map_err(storage)?;
        let broken = tx
            .prepare("PRAGMA foreign_key_check")
            .map_err(storage)?
            .exists([])
            .map_err(storage)?;
        if broken {
            return Err(Error::Storage);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "organization.fresh_start",
            &now()?.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok((agents.max(0) as u64, profiles))
    }
}

fn require_idle(conn: &Connection) -> Result<()> {
    let running: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE state='running')",
            [],
            |r| r.get(0),
        )
        .map_err(storage)?;
    if running {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn triggers_on(tx: &Transaction<'_>, tables: &[&str]) -> Result<Vec<(String, String)>> {
    let mut statement = tx
        .prepare("SELECT name,tbl_name,sql FROM sqlite_master WHERE type='trigger'")
        .map_err(storage)?;
    let rows = statement
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(storage)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(storage)?;
    Ok(rows
        .into_iter()
        .filter(|(_, table, _)| tables.contains(&table.as_str()))
        .map(|(name, _, sql)| (name, sql))
        .collect())
}

/// Vaults and skills stay, but no longer name agents or departments which are gone.
fn unassign_documents(tx: &Transaction<'_>) -> Result<()> {
    fn clear(value: &mut Value) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(clear),
            Value::Object(fields) => {
                for (name, field) in fields {
                    if name == "assigned_agent_ids" || name == "assigned_department_ids" {
                        *field = Value::Array(Vec::new());
                    } else {
                        clear(field);
                    }
                }
            }
            _ => {}
        }
    }
    for key in ["vaults", "catalog"] {
        let saved = tx
            .prepare("SELECT document FROM ui_documents WHERE key=?1")
            .map_err(storage)?
            .query_map([key], |r| r.get::<_, String>(0))
            .map_err(storage)?
            .next()
            .transpose()
            .map_err(storage)?;
        if let Some(saved) = saved {
            let mut document: Value = serde_json::from_str(&saved).map_err(storage)?;
            clear(&mut document);
            tx.execute(
                "UPDATE ui_documents SET document=?2 WHERE key=?1",
                params![key, document.to_string()],
            )
            .map_err(storage)?;
        }
    }
    Ok(())
}

/// Deletes one account's folder; a link in its place is left alone.
fn remove_account_folder(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path).is_ok(),
        Ok(_) => false,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, EnqueueRequest, Execution, Scope, Secret};

    #[test]
    fn every_table_is_either_cleared_or_kept() {
        let (_dir, store, org, _) = crate::tests::fixture();
        let db = store.open(org).unwrap();
        let tables = db
            .conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        for table in &tables {
            let cleared = CLEARED.contains(&table.as_str());
            let kept = KEPT.contains(&table.as_str());
            assert!(cleared != kept, "{table} must be in exactly one list");
        }
        assert_eq!(tables.len(), CLEARED.len() + KEPT.len());
    }

    #[test]
    fn only_the_owner_starts_over_and_sign_in_survives() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let organization: String = org
            .conn
            .query_row("SELECT name FROM organization", [], |r| r.get(0))
            .unwrap();
        let profile = org
            .create_profile(&owner, "cloud", DriverKind::Mock, false)
            .unwrap();
        let account = org.folder.join("profiles").join(profile.id.to_string());
        assert!(account.is_dir());
        let helper = org.create_agent(&owner, "helper", profile.id).unwrap().id;
        let request = |key, agent| EnqueueRequest {
            input: "work",
            shared: false,
            approval: false,
            key,
            execution: &Execution::Mock,
            agent_id: Some(agent),
            session_id: None,
            channel_id: None,
        };
        let task = org
            .enqueue_request(&owner, &request("one", helper))
            .unwrap();
        // A record which refuses ordinary deletion.
        org.conn.pragma_update(None, "foreign_keys", false).unwrap();
        org.conn
            .execute(
                "INSERT INTO collaboration_message_owners(message_id,task_id,agent_id,root_message_id,room_id,assigned_at) VALUES('m',?1,?2,'m','r',1)",
                params![task.id.to_string(), helper.to_string()],
            )
            .unwrap();
        org.conn.pragma_update(None, "foreign_keys", true).unwrap();
        let trigger_count = |db: &OrgStore| -> i64 {
            db.conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let triggers = trigger_count(&org);

        assert!(matches!(
            org.fresh_start(&owner, "wrong"),
            Err(Error::InvalidInput)
        ));
        let admin = Principal {
            role: Role::Admin,
            scope: Scope::Admin,
            ..owner.clone()
        };
        assert!(matches!(
            org.fresh_start(&admin, &organization),
            Err(Error::Forbidden)
        ));
        org.conn
            .execute("UPDATE tasks SET state='running'", [])
            .unwrap();
        assert!(matches!(
            org.fresh_start(&owner, &organization),
            Err(Error::Conflict)
        ));
        org.conn
            .execute("UPDATE tasks SET state='queued'", [])
            .unwrap();

        let report = org.fresh_start(&owner, &organization).unwrap();
        assert_eq!(report.removed_agents, 2);
        assert_eq!(report.removed_profiles, 2);
        assert_eq!(report.folders_left, 0);
        assert!(!account.exists());
        assert!(org.folder.join("backups").join(&report.backup).is_file());
        assert_eq!(trigger_count(&org), triggers);

        drop(org);
        let mut org = store.open(org_id).unwrap();
        let owner = org
            .authenticate(&Secret::new(token.expose().to_owned()))
            .unwrap();
        let agents = org.agents(&owner).unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].name, "lead");
        assert!(matches!(org.task(&owner, task.id), Err(Error::NotFound)));
        org.enqueue_request(&owner, &request("one", agents[0].id))
            .unwrap();
        assert!(org.verify_audit().unwrap() > 0);
    }
}
