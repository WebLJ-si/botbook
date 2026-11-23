//! Profiles have identity-derived private directories; no credentials are imported.
use super::{OrgStore, audit, private_dir, storage, uuid};
use botbook_core::{Agent, DriverKind, Error, Principal, Profile, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use std::path::PathBuf;

#[derive(Debug)]
pub struct ProfilePaths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub workspace: PathBuf,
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
    Ok((uuid(agent)?, uuid(profile)?))
}
fn label(value: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        Err(Error::InvalidInput)
    } else {
        Ok(())
    }
}
impl OrgStore {
    pub fn profiles(&self, actor: &Principal) -> Result<Vec<Profile>> {
        actor.read(false)?;
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,kind,subscription_opt_in FROM profiles ORDER BY id LIMIT 100")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            })
            .map_err(storage)?;
        rows.map(|row| {
            let (id, name, kind, subscription_opt_in) = row.map_err(storage)?;
            Ok(Profile {
                id: uuid(id)?,
                name,
                kind: kind.parse()?,
                subscription_opt_in,
            })
        })
        .collect()
    }
    pub fn profile_for_worker(&self, id: Uuid) -> Result<Profile> {
        let (name, kind, subscription_opt_in) = self
            .conn
            .query_row(
                "SELECT name,kind,subscription_opt_in FROM profiles WHERE id=?1",
                [id.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, bool>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        Ok(Profile {
            id,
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
            "INSERT INTO profiles(id,name,kind,subscription_opt_in) VALUES (?1,?2,?3,?4)",
            params![id.to_string(), name, kind.key(), subscription_opt_in],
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
            name: name.into(),
            kind,
            subscription_opt_in,
        })
    }
    /// Trusted local runner path construction; never accepts a path or a credential from the API.
    pub fn profile_paths(&self, actor: &Principal, id: Uuid) -> Result<ProfilePaths> {
        actor.admin()?;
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
            .prepare("SELECT id,name,profile_id FROM agents ORDER BY id LIMIT 100")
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
            "INSERT INTO agents(id,name,profile_id) VALUES (?1,?2,?3)",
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
    use crate::tests::fixture;
    use botbook_core::{EnqueueRequest, Execution};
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
}
