//! Profiles have identity-derived private directories; no credentials are imported.
use super::{OrgStore, audit, private_dir, storage, uuid, validate_actor};
use botbook_core::{Agent, DriverKind, Error, Principal, Profile, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use std::path::PathBuf;

#[derive(Debug)]
pub struct ProfilePaths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub workspace: PathBuf,
}
/// False once an agent is in the bin or its lead removed it. Every path which creates, authorizes
/// or claims work asks here.
pub(super) fn agent_is_active(tx: &Transaction<'_>, agent: Uuid) -> Result<bool> {
    tx.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM removed_agents WHERE agent_id=?1) AND NOT EXISTS(SELECT 1 FROM lead_delegation_children WHERE child_agent_id=?1 AND active=0)",
        [agent.to_string()],
        |row| row.get(0),
    )
    .map_err(storage)
}
/// Agents which take a place under the organization cap: those neither binned nor removed by a lead.
pub(super) fn live_agents(tx: &Transaction<'_>) -> Result<usize> {
    let count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM agents WHERE id NOT IN (SELECT agent_id FROM removed_agents) AND id NOT IN (SELECT child_agent_id FROM lead_delegation_children WHERE active=0)",
            [],
            |row| row.get(0),
        )
        .map_err(storage)?;
    usize::try_from(count).map_err(storage)
}
/// Frees the name of an agent which leaves: ` ~` and the start of its id keep it unique.
pub(super) fn retire_name(tx: &Transaction<'_>, agent: &str) -> Result<()> {
    tx.execute(
        "UPDATE agents SET name=name||' ~'||substr(id,1,8) WHERE id=?1 AND name NOT LIKE '% ~'||substr(id,1,8)",
        [agent],
    )
    .map_err(storage)?;
    Ok(())
}
/// Frees `name` when its holder is a child removed before removal renamed it.
pub(super) fn release_removed_child_name(tx: &Transaction<'_>, name: &str) -> Result<()> {
    let holder: Option<String> = tx
        .query_row(
            "SELECT a.id FROM agents a JOIN lead_delegation_children c ON c.child_agent_id=a.id WHERE a.name=?1 AND c.active=0",
            [name],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?;
    holder.map_or(Ok(()), |id| retire_name(tx, &id))
}
pub(super) fn resolve_agent(tx: &Transaction<'_>, requested: Option<Uuid>) -> Result<(Uuid, Uuid)> {
    let row: Option<(String, String)> = match requested {
        Some(id) => tx
            .query_row(
                "SELECT id,profile_id FROM agents WHERE id=?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)?,
        None => tx
            .query_row(
                "SELECT id,profile_id FROM agents WHERE name='lead'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)?,
    };
    let (agent, profile) = row.ok_or(Error::NotFound)?;
    let agent = uuid(agent)?;
    if !agent_is_active(tx, agent)? {
        return Err(Error::NotFound);
    }
    Ok((agent, uuid(profile)?))
}
fn label(value: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        Err(Error::InvalidInput)
    } else {
        Ok(())
    }
}
pub(super) fn authorize_profile_use(tx: &Transaction<'_>, user: Uuid, profile: Uuid) -> Result<()> {
    let allowed: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM profiles p JOIN users u ON u.id=?1 WHERE p.id=?2 AND u.role IN ('owner','admin','member') AND (p.kind='mock' OR p.owner_user_id=u.id))", params![user.to_string(), profile.to_string()], |row| row.get(0)).map_err(storage)?;
    if allowed {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct SandboxBindings {
    pub agents: std::collections::BTreeMap<Uuid, Uuid>,
    pub departments: std::collections::BTreeMap<Uuid, Uuid>,
}

impl OrgStore {
    pub fn list_sandbox_bindings(&self, actor: &Principal) -> Result<SandboxBindings> {
        actor.read(false)?;
        let mut agents = std::collections::BTreeMap::new();
        let mut departments = std::collections::BTreeMap::new();
        let mut stmt = self
            .conn
            .prepare("SELECT target_kind, target_id, node_id FROM sandbox_node_bindings")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(storage)?;
        for row in rows {
            let (kind, id, node) = row.map_err(storage)?;
            if kind == "agent" {
                agents.insert(uuid(id)?, uuid(node)?);
            } else if kind == "department" {
                departments.insert(uuid(id)?, uuid(node)?);
            }
        }
        Ok(SandboxBindings {
            agents,
            departments,
        })
    }

    pub fn set_agent_sandbox_node(
        &mut self,
        actor: &Principal,
        agent_id: Uuid,
        node_id: Option<Uuid>,
    ) -> Result<()> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM agents WHERE id=?1",
                [agent_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if exists == 0 {
            return Err(Error::NotFound);
        }
        if let Some(nid) = node_id {
            let state: Option<String> = tx
                .query_row(
                    "SELECT state FROM remote_desktop_nodes WHERE id=?1",
                    [nid.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage)?;
            if state.as_deref() != Some("approved") {
                return Err(Error::NotFound);
            }
            tx.execute(
                "INSERT INTO sandbox_node_bindings(target_kind, target_id, node_id) VALUES('agent', ?1, ?2) ON CONFLICT(target_kind, target_id) DO UPDATE SET node_id=excluded.node_id",
                params![agent_id.to_string(), nid.to_string()],
            )
            .map_err(storage)?;
        } else {
            tx.execute(
                "DELETE FROM sandbox_node_bindings WHERE target_kind='agent' AND target_id=?1",
                [agent_id.to_string()],
            )
            .map_err(storage)?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent.sandbox_node_set",
            &agent_id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(())
    }

    pub fn set_department_sandbox_node(
        &mut self,
        actor: &Principal,
        department_id: Uuid,
        node_id: Option<Uuid>,
    ) -> Result<()> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM organization_departments WHERE id=?1",
                [department_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if exists == 0 {
            return Err(Error::NotFound);
        }
        if let Some(nid) = node_id {
            let state: Option<String> = tx
                .query_row(
                    "SELECT state FROM remote_desktop_nodes WHERE id=?1",
                    [nid.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage)?;
            if state.as_deref() != Some("approved") {
                return Err(Error::NotFound);
            }
            tx.execute(
                "INSERT INTO sandbox_node_bindings(target_kind, target_id, node_id) VALUES('department', ?1, ?2) ON CONFLICT(target_kind, target_id) DO UPDATE SET node_id=excluded.node_id",
                params![department_id.to_string(), nid.to_string()],
            )
            .map_err(storage)?;
        } else {
            tx.execute(
                "DELETE FROM sandbox_node_bindings WHERE target_kind='department' AND target_id=?1",
                [department_id.to_string()],
            )
            .map_err(storage)?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "department.sandbox_node_set",
            &department_id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(())
    }

    pub fn effective_agent_sandbox_node(&self, agent_id: Uuid) -> Result<Option<Uuid>> {
        let direct: Option<String> = self
            .conn
            .query_row(
                "SELECT node_id FROM sandbox_node_bindings WHERE target_kind='agent' AND target_id=?1",
                [agent_id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(id) = direct {
            return Ok(Some(uuid(id)?));
        }
        let inherited: Option<String> = self
            .conn
            .query_row(
                "SELECT b.node_id FROM organization_department_members da JOIN sandbox_node_bindings b ON b.target_kind='department' AND b.target_id=da.department_id WHERE da.agent_id=?1 ORDER BY da.department_id LIMIT 1",
                [agent_id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        inherited.map(uuid).transpose()
    }

    pub fn record_local_model_action(
        &mut self,
        actor: &Principal,
        preset_id: &str,
        action: &str,
    ) -> Result<()> {
        if !matches!(
            action,
            "local_model.install"
                | "local_model.start"
                | "local_model.stop"
                | "local_model.runtime_start"
                | "local_model.runtime_stop"
        ) || preset_id.is_empty()
            || preset_id.len() > 64
        {
            return Err(Error::InvalidInput);
        }
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        audit(&tx, &actor.user_id.to_string(), action, preset_id)?;
        tx.commit().map_err(storage)?;
        Ok(())
    }

    pub fn record_agent_dashboard_update(
        &mut self,
        actor: &Principal,
        agent_id: Uuid,
    ) -> Result<()> {
        actor.admin()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM agents WHERE id=?1",
                [agent_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if exists == 0 {
            return Err(Error::NotFound);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent.dashboard_updated",
            &agent_id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(())
    }

    pub fn record_online_backup(&mut self, actor: &Principal, filename: &str) -> Result<()> {
        actor.admin()?;
        if filename.is_empty() || filename.len() > 128 || filename.contains('/') {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "store.backup_created",
            filename,
        )?;
        tx.commit().map_err(storage)?;
        Ok(())
    }

    pub fn record_profile_connection(
        &mut self,
        actor: &Principal,
        id: Uuid,
        action: &str,
    ) -> Result<()> {
        if !matches!(
            action,
            "profile.connection_requested"
                | "profile.connection_code_submitted"
                | "profile.connection_cancel_requested"
                | "profile.limits_requested"
        ) {
            return Err(Error::InvalidInput);
        }
        actor.write()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let owner: String = tx
            .query_row(
                "SELECT owner_user_id FROM profiles WHERE id=?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if owner != actor.user_id.to_string() {
            return Err(Error::Forbidden);
        }
        audit(&tx, &actor.user_id.to_string(), action, &id.to_string())?;
        tx.commit().map_err(storage)
    }
    /// Subscription profiles belong to one human identity, even when another caller is an admin.
    pub fn owned_profile(&self, actor: &Principal, id: Uuid) -> Result<Profile> {
        actor.write()?;
        let profile = self.profile_for_worker(id)?;
        if profile.owner_user_id != actor.user_id {
            return Err(Error::Forbidden);
        }
        Ok(profile)
    }
    pub fn set_profile_consent(
        &mut self,
        actor: &Principal,
        id: Uuid,
        consent: bool,
    ) -> Result<()> {
        actor.write()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let (owner, kind): (String, String) = tx
            .query_row(
                "SELECT owner_user_id,kind FROM profiles WHERE id=?1",
                [id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if owner != actor.user_id.to_string() {
            return Err(Error::Forbidden);
        }
        if consent && kind != "claude_cli" {
            return Err(Error::InvalidInput);
        }
        tx.execute(
            "UPDATE profiles SET subscription_opt_in=?1 WHERE id=?2",
            params![consent, id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            if consent {
                "profile.subscription_enabled"
            } else {
                "profile.subscription_disabled"
            },
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
    /// Recheck the creator against the captured profile immediately before executing queued work.
    pub fn profile_for_task(&mut self, task: Uuid) -> Result<Profile> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (user, profile): (String, String) = tx
            .query_row(
                "SELECT t.created_by,e.profile_id FROM tasks t JOIN execution_attempts e ON e.task_id=t.id AND e.state='running' WHERE t.id=?1 AND t.state='running'",
                [task.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        super::collaboration::authorize_collaboration_task(&tx, task)?;
        authorize_profile_use(&tx, uuid(user)?, uuid(profile.clone())?)?;
        if !super::collaboration::backup_authorized(&tx, task, uuid(profile.clone())?)? {
            return Err(Error::Forbidden);
        }
        tx.commit().map_err(storage)?;
        self.profile_for_worker(uuid(profile)?)
    }
    pub fn profiles(&self, actor: &Principal) -> Result<Vec<Profile>> {
        actor.read(false)?;
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,kind,subscription_opt_in,owner_user_id FROM profiles ORDER BY id LIMIT 100")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|row| {
            let (id, name, kind, subscription_opt_in, owner) = row.map_err(storage)?;
            Ok(Profile {
                id: uuid(id)?,
                owner_user_id: uuid(owner)?,
                name,
                kind: kind.parse()?,
                subscription_opt_in,
            })
        })
        .collect()
    }
    pub fn profile_for_worker(&self, id: Uuid) -> Result<Profile> {
        let (name, kind, subscription_opt_in, owner) = self
            .conn
            .query_row(
                "SELECT name,kind,subscription_opt_in,owner_user_id FROM profiles WHERE id=?1",
                [id.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, bool>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        Ok(Profile {
            id,
            owner_user_id: uuid(owner)?,
            name,
            kind: kind.parse()?,
            subscription_opt_in,
        })
    }
    pub fn create_profile(
        &mut self,
        actor: &Principal,
        name: &str,
        kind: DriverKind,
        subscription_opt_in: bool,
    ) -> Result<Profile> {
        actor.admin()?;
        label(name)?;
        if subscription_opt_in && kind != DriverKind::ClaudeCli {
            return Err(Error::InvalidInput);
        }
        let id = Uuid::new_v4();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM profiles WHERE name=?1)",
                [name],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if exists {
            return Err(Error::Conflict);
        }
        tx.execute(
            "INSERT INTO profiles(id,name,kind,subscription_opt_in,owner_user_id) VALUES (?1,?2,?3,?4,?5)",
            params![id.to_string(), name, kind.key(), subscription_opt_in, actor.user_id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "profile.created",
            &id.to_string(),
        )?;
        // Directory operations precede commit; only private empty directories can remain on SQL failure.
        let base = self.folder.join("profiles").join(id.to_string());
        for path in [
            &self.folder.join("profiles"),
            &base,
            &base.join("home"),
            &base.join("config"),
            &base.join("workspace"),
        ] {
            private_dir(path)?;
        }
        tx.commit().map_err(storage)?;
        Ok(Profile {
            id,
            owner_user_id: actor.user_id,
            name: name.into(),
            kind,
            subscription_opt_in,
        })
    }
    /// Trusted local runner path construction; never accepts a path or a credential from the API.
    pub fn profile_paths(&self, actor: &Principal, id: Uuid) -> Result<ProfilePaths> {
        actor.admin()?;
        self.materialize_profile_paths(id)
    }
    pub fn owned_profile_paths(&self, actor: &Principal, id: Uuid) -> Result<ProfilePaths> {
        self.owned_profile(actor, id)?;
        self.materialize_profile_paths(id)
    }
    pub fn task_profile_paths(&mut self, task: Uuid) -> Result<ProfilePaths> {
        let profile = self.profile_for_task(task)?;
        self.materialize_profile_paths(profile.id)
    }
    /// Inspect a route candidate only after confirming that the running task's frozen snapshot
    /// names it and that the task creator still has authority to use it. No credential is read.
    pub fn route_profile_for_task(&mut self, task: Uuid, profile: Uuid) -> Result<Profile> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (user, primary, snapshot, state): (String, String, String, String) = tx
            .query_row(
                "SELECT created_by,profile_id,route_snapshot,state FROM tasks WHERE id=?1",
                [task.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        if state != "running" {
            return Err(Error::Conflict);
        }
        let route: botbook_core::routing::AgentRouteConfig =
            serde_json::from_str(&snapshot).map_err(storage)?;
        let is_candidate = if route.links.is_empty() {
            primary == profile.to_string()
        } else {
            route.links.iter().any(|link| link.profile_id == profile)
        };
        if !is_candidate {
            return Err(Error::Forbidden);
        }
        super::collaboration::authorize_collaboration_task(&tx, task)?;
        authorize_profile_use(&tx, uuid(user)?, profile)?;
        // The daemon's route policy skips a candidate which the claim gate would refuse.
        if !super::access_rules::may_use(&tx, task, profile)? {
            return Err(Error::Forbidden);
        }
        tx.commit().map_err(storage)?;
        self.profile_for_worker(profile)
    }
    /// Materialize paths for an authorized frozen route candidate beneath this organization.
    pub fn route_profile_paths_for_task(
        &mut self,
        task: Uuid,
        profile: Uuid,
    ) -> Result<ProfilePaths> {
        self.route_profile_for_task(task, profile)?;
        self.materialize_profile_paths(profile)
    }
    pub(super) fn materialize_profile_paths(&self, id: Uuid) -> Result<ProfilePaths> {
        self.profile_for_worker(id)?;
        let root = self.folder.join("profiles");
        private_dir(&root)?;
        let base = root.join(id.to_string());
        private_dir(&base)?;
        let home = base.join("home");
        let config = base.join("config");
        let workspace = base.join("workspace");
        for path in [&home, &config, &workspace] {
            private_dir(path)?;
        }
        Ok(ProfilePaths {
            home,
            config,
            workspace,
        })
    }
    pub fn agents(&self, actor: &Principal) -> Result<Vec<Agent>> {
        actor.read(false)?;
        let mut stmt = self
            .conn
            .prepare("SELECT a.id,a.name,a.profile_id FROM agents a WHERE NOT EXISTS(SELECT 1 FROM lead_delegation_children c WHERE c.child_agent_id=a.id AND c.active=0) AND a.id NOT IN (SELECT agent_id FROM removed_agents) ORDER BY a.id LIMIT 100")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|row| {
            let (id, name, profile) = row.map_err(storage)?;
            Ok(Agent {
                id: uuid(id)?,
                name,
                profile_id: uuid(profile)?,
            })
        })
        .collect()
    }
    pub fn create_agent(
        &mut self,
        actor: &Principal,
        name: &str,
        profile_id: Uuid,
    ) -> Result<Agent> {
        actor.admin()?;
        label(name)?;
        self.profile_for_worker(profile_id)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        if live_agents(&tx)? >= botbook_core::MAX_ORGANIZATION_AGENTS {
            return Err(Error::InvalidInput);
        }
        release_removed_child_name(&tx, name)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agents WHERE name=?1)",
                [name],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if exists {
            return Err(Error::Conflict);
        }
        let id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO agents(id,name,profile_id,default_route_selection) VALUES (?1,?2,?3,'cost_aware')",
            params![id.to_string(), name, profile_id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent.created",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(Agent {
            id,
            name: name.into(),
            profile_id,
        })
    }
    pub fn rebind_agent(&mut self, actor: &Principal, agent: Uuid, profile: Uuid) -> Result<()> {
        actor.admin()?;
        self.profile_for_worker(profile)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        if tx
            .execute(
                "UPDATE agents SET profile_id=?1 WHERE id=?2",
                params![profile.to_string(), agent.to_string()],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::NotFound);
        }
        if tx
            .execute(
                "DELETE FROM agent_routes WHERE agent_id=?1",
                [agent.to_string()],
            )
            .map_err(storage)?
            > 0
        {
            audit(
                &tx,
                &actor.user_id.to_string(),
                "agent.route_reset_after_rebind",
                &agent.to_string(),
            )?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent.rebound",
            &agent.to_string(),
        )?;
        tx.commit().map_err(storage)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_department_node_binding_is_stored_and_inherited_by_its_agents() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let agent = db.agents(&owner).unwrap()[0].id;
        let department = db.create_department(&owner, "lab", "Lab", "").unwrap();
        db.set_department_members(&owner, department.id, &[agent], department.revision)
            .unwrap();
        let node = db.approve_remote_desktop_node(&owner, "desk").unwrap().id;
        db.set_department_sandbox_node(&owner, department.id, Some(node))
            .unwrap();
        assert_eq!(db.effective_agent_sandbox_node(agent).unwrap(), Some(node));
        db.set_department_sandbox_node(&owner, department.id, None)
            .unwrap();
        assert_eq!(db.effective_agent_sandbox_node(agent).unwrap(), None);
    }
    use crate::tests::fixture;
    use botbook_core::{EnqueueRequest, Execution};
    #[test]
    fn deleting_a_department_removes_its_node_binding() {
        let (_dir, store, org_id, token) = fixture();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let department = db.create_department(&owner, "lab", "Lab", "").unwrap();
        let node = db.approve_remote_desktop_node(&owner, "desk").unwrap().id;
        db.set_department_sandbox_node(&owner, department.id, Some(node))
            .unwrap();
        db.delete_department(&owner, department.id, department.revision)
            .unwrap();
        let left: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM sandbox_node_bindings", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(left, 0);
    }
    #[test]
    fn configured_agents_fit_the_shared_directory_limit() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile = db.agents(&actor).unwrap()[0].profile_id;
        for index in 1..botbook_core::MAX_ORGANIZATION_AGENTS {
            db.create_agent(&actor, &format!("agent-{index}"), profile)
                .unwrap();
        }
        assert!(matches!(
            db.create_agent(&actor, "one-too-many", profile),
            Err(Error::InvalidInput)
        ));
        let (directory, truncated) = db.agent_directory(&actor).unwrap();
        assert_eq!(directory.len(), botbook_core::MAX_ORGANIZATION_AGENTS);
        assert!(!truncated);
        db.verify_audit().unwrap();
    }
    #[test]
    fn paid_profiles_are_owned_and_cannot_be_borrowed_even_by_another_admin() {
        let (_dir, store, org, owner_token) = fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let admin_token = db
            .create_user(
                &owner,
                "colleague",
                &botbook_core::Secret::new("colleague password fixture".into()),
                botbook_core::Role::Admin,
                botbook_core::Scope::Admin,
            )
            .unwrap();
        let admin = db.authenticate(&admin_token).unwrap();
        let personal = db
            .create_profile(&admin, "personal-claude", DriverKind::ClaudeCli, false)
            .unwrap();
        assert_eq!(personal.owner_user_id, admin.user_id);
        assert!(matches!(
            db.owned_profile(&owner, personal.id),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.set_profile_consent(&owner, personal.id, true),
            Err(Error::Forbidden)
        ));
        db.set_profile_consent(&admin, personal.id, true).unwrap();
        assert!(
            db.owned_profile(&admin, personal.id)
                .unwrap()
                .subscription_opt_in
        );
        let agent = db
            .create_agent(&owner, "personal-agent", personal.id)
            .unwrap();
        let request = EnqueueRequest {
            input: "hello",
            shared: false,
            approval: false,
            key: "owned",
            execution: &Execution::Agent,
            agent_id: Some(agent.id),
            session_id: None,
            channel_id: None,
        };
        assert!(matches!(
            db.enqueue_request(&owner, &request),
            Err(Error::Forbidden)
        ));
        let task = db.enqueue_request(&admin, &request).unwrap();
        assert_eq!(db.claim().unwrap().unwrap().id, task.id);
        assert_eq!(
            db.profile_for_task(task.id).unwrap().owner_user_id,
            admin.user_id
        );
        // A role downgrade between enqueue and execution is rechecked, not frozen as authority.
        db.conn
            .execute(
                "UPDATE users SET role='reader' WHERE id=?1",
                [admin.user_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.profile_for_task(task.id),
            Err(Error::Forbidden)
        ));
        assert!(
            db.conn
                .execute(
                    "UPDATE profiles SET owner_user_id=?1 WHERE id=?2",
                    params![owner.user_id.to_string(), personal.id.to_string()]
                )
                .is_err()
        );
        db.verify_audit().unwrap();
    }
    #[test]
    fn version_eight_migration_recovers_profile_creator_and_default_owner() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::Store::new(dir.path()).unwrap();
        let org = Uuid::new_v4();
        let owner_id = Uuid::new_v4();
        let admin_id = Uuid::new_v4();
        let personal_id = Uuid::new_v4();
        let mock_id = Uuid::new_v4();
        let folder = dir.path().join("organizations").join(org.to_string());
        std::fs::create_dir_all(&folder).unwrap();
        let mut conn = rusqlite::Connection::open(folder.join("store.sqlite")).unwrap();
        // Construct an actual version-eight database, without later tables or triggers.
        for migration in [
            include_str!("../migrations/001.sql"),
            include_str!("../migrations/002-identity.sql"),
            include_str!("../migrations/003-mfa.sql"),
            include_str!("../migrations/004-mechanical.sql"),
            include_str!("../migrations/005-profiles.sql"),
            include_str!("../migrations/006-sessions.sql"),
            include_str!("../migrations/007-telegram.sql"),
            include_str!("../migrations/008-telegram-delivery.sql"),
        ] {
            conn.execute_batch(migration).unwrap();
        }
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO organization VALUES(?1,'Legacy')",
            [org.to_string()],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO users VALUES(?1,'owner','fixture-hash','owner')",
            [owner_id.to_string()],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO users VALUES(?1,'admin','fixture-hash','admin')",
            [admin_id.to_string()],
        )
        .unwrap();
        tx.execute("INSERT INTO profiles(id,kind,subscription_opt_in,name) VALUES(?1,'mock',0,'default-mock')",[mock_id.to_string()]).unwrap();
        tx.execute("INSERT INTO profiles(id,kind,subscription_opt_in,name) VALUES(?1,'codex_cli',0,'personal')",[personal_id.to_string()]).unwrap();
        audit(
            &tx,
            &admin_id.to_string(),
            "profile.created",
            &personal_id.to_string(),
        )
        .unwrap();
        let owner_token = crate::issue(&tx, owner_id, botbook_core::Scope::Admin).unwrap();
        tx.commit().unwrap();
        drop(conn);
        let db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        assert_eq!(
            db.profile_for_worker(personal_id).unwrap().owner_user_id,
            admin_id
        );
        let default = db
            .profiles(&owner)
            .unwrap()
            .into_iter()
            .find(|p| p.kind == DriverKind::Mock)
            .unwrap();
        assert_eq!(default.owner_user_id, owner.user_id);
        db.verify_audit().unwrap();
    }
    #[test]
    fn agent_rebind_rechecks_revoked_and_downgraded_authority() {
        for revoke in [true, false] {
            let (_dir, store, id, token) = fixture();
            let mut db = store.open(id).unwrap();
            let actor = db.authenticate(&token).unwrap();
            let agent = db.agents(&actor).unwrap()[0].clone();
            let replacement = db
                .create_profile(&actor, "replacement", DriverKind::Mock, false)
                .unwrap();
            db.set_agent_route(
                &actor,
                agent.id,
                vec![botbook_core::routing::ChainLink::new(
                    agent.profile_id,
                    botbook_core::routing::LinkMode::Auto,
                )],
                botbook_core::routing::BotPolicy::default(),
                0,
            )
            .unwrap();
            let audit_before = db.verify_audit().unwrap();
            if revoke {
                db.conn
                    .execute(
                        "UPDATE tokens SET revoked=1 WHERE id=?1",
                        [actor.token_id.to_string()],
                    )
                    .unwrap();
            } else {
                db.conn
                    .execute(
                        "UPDATE users SET role='reader' WHERE id=?1",
                        [actor.user_id.to_string()],
                    )
                    .unwrap();
            }
            assert!(matches!(
                db.rebind_agent(&actor, agent.id, replacement.id),
                Err(Error::Unauthorized)
            ));
            let binding: String = db
                .conn
                .query_row(
                    "SELECT profile_id FROM agents WHERE id=?1",
                    [agent.id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(binding, agent.profile_id.to_string());
            let routes: i64 = db
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM agent_routes WHERE agent_id=?1",
                    [agent.id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(routes, 1);
            assert_eq!(db.verify_audit().unwrap(), audit_before);
        }
    }
    #[test]
    fn profiles_are_separate_and_queued_tasks_keep_their_binding() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let a = db
            .create_profile(&actor, "../label-only", DriverKind::CodexCli, false)
            .unwrap();
        let b = db
            .create_profile(&actor, "second", DriverKind::ClaudeCli, false)
            .unwrap();
        assert!(!b.subscription_opt_in);
        let first = db.profile_paths(&actor, a.id).unwrap();
        let second = db.profile_paths(&actor, b.id).unwrap();
        assert_ne!(first.config, second.config);
        assert!(
            !first.config.exists() || std::fs::read_dir(&first.config).unwrap().next().is_none()
        );
        assert!(
            first
                .config
                .starts_with(db.folder.join("profiles").join(a.id.to_string()))
        );
        let agent = db.create_agent(&actor, "worker", a.id).unwrap();
        let task = db
            .enqueue_request(
                &actor,
                &EnqueueRequest {
                    input: "test",
                    shared: false,
                    approval: false,
                    key: "binding",
                    execution: &Execution::Agent,
                    agent_id: Some(agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        db.rebind_agent(&actor, agent.id, b.id).unwrap();
        let task = db.task(&actor, task.id).unwrap();
        assert_eq!(task.profile_id, a.id);
        assert_eq!(db.claim().unwrap().unwrap().profile_id, a.id);
        assert!(
            db.create_profile(&actor, "second", DriverKind::Mock, false)
                .is_err()
        );
        assert!(db.create_agent(&actor, "other", Uuid::new_v4()).is_err());
        assert!(db.verify_audit().is_ok());
    }
    #[test]
    fn codex_and_claude_profiles_have_isolated_paths_and_owner_scope() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let other_token = db
            .create_user(
                &owner,
                "other-admin",
                &botbook_core::Secret::new("other admin password fixture".into()),
                botbook_core::Role::Admin,
                botbook_core::Scope::Admin,
            )
            .unwrap();
        let other_admin = db.authenticate(&other_token).unwrap();

        let profiles = [
            db.create_profile(&owner, "codex-one", DriverKind::CodexCli, false)
                .unwrap(),
            db.create_profile(&owner, "codex-two", DriverKind::CodexCli, false)
                .unwrap(),
            db.create_profile(&owner, "claude-one", DriverKind::ClaudeCli, false)
                .unwrap(),
            db.create_profile(&owner, "claude-two", DriverKind::ClaudeCli, false)
                .unwrap(),
        ];
        let paths = profiles
            .iter()
            .map(|profile| db.owned_profile_paths(&owner, profile.id).unwrap())
            .collect::<Vec<_>>();

        for profile in &profiles {
            assert_eq!(profile.owner_user_id, owner.user_id);
            assert!(matches!(
                db.owned_profile_paths(&other_admin, profile.id),
                Err(Error::Forbidden)
            ));
        }
        for index in 0..paths.len() {
            for other_index in (index + 1)..paths.len() {
                assert_ne!(paths[index].home, paths[other_index].home);
                assert_ne!(paths[index].config, paths[other_index].config);
                assert_ne!(paths[index].workspace, paths[other_index].workspace);
            }
        }
        for (profile, profile_paths) in profiles.iter().zip(&paths) {
            let profile_root = db.folder.join("profiles").join(profile.id.to_string());
            for path in [
                &profile_paths.home,
                &profile_paths.config,
                &profile_paths.workspace,
            ] {
                assert!(path.starts_with(&profile_root));
                assert!(std::fs::read_dir(path).unwrap().next().is_none());
            }
        }
    }
    #[cfg(unix)]
    #[test]
    fn profile_directory_symlinks_are_rejected() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(&actor, "isolated", DriverKind::CodexCli, false)
            .unwrap();
        let paths = db.profile_paths(&actor, profile.id).unwrap();
        std::fs::remove_dir(&paths.home).unwrap();
        let target = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(target.path(), &paths.home).unwrap();
        assert!(db.profile_paths(&actor, profile.id).is_err());
    }

    #[test]
    fn antigravity_cli_profile_and_execution_attempt_round_trip() {
        let (_dir, store, id, token) = fixture();
        let mut db = store.open(id).unwrap();
        let actor = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(
                &actor,
                "antigravity-main",
                DriverKind::AntigravityCli,
                false,
            )
            .unwrap();
        assert_eq!(profile.kind, DriverKind::AntigravityCli);
        assert_eq!(profile.kind.key(), "antigravity_cli");
        assert_eq!(
            "antigravity_cli".parse::<DriverKind>().unwrap(),
            DriverKind::AntigravityCli
        );
        let agent = db.create_agent(&actor, "agy-agent", profile.id).unwrap();
        let task = db
            .enqueue(
                &actor,
                "Check antigravity attempt",
                false,
                false,
                "agy-attempt-test",
            )
            .unwrap();
        db.conn
            .execute(
                "INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement,input_tokens,cached_input_tokens,output_tokens) VALUES(?1,?2,?3,?4,'antigravity_cli','completed',10,20,'provider_reported',10,2,5)",
                rusqlite::params![
                    Uuid::new_v4().to_string(),
                    task.id.to_string(),
                    agent.id.to_string(),
                    profile.id.to_string(),
                ],
            )
            .unwrap();
    }
}
