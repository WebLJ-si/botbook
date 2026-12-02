//! Letta memory servers and their links to agents and departments. Administrators only; the API
//! key is sealed in the database and has no read path here. Runtime calls to Letta are not built.
use super::{OrgStore, audit, now, profiles, storage, uuid, validate_actor};
use botbook_core::letta::*;
use botbook_core::{Error, Principal, Result, Secret, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

const MAX_SERVERS: i64 = 64;
const MAX_LINKS: usize = 256;

/// What an update does to the stored key.
pub enum LettaKeyChange {
    Keep,
    Clear,
    Set(Secret),
}

fn admin_tx<'a>(store: &'a mut OrgStore, actor: &Principal) -> Result<Transaction<'a>> {
    actor.write()?;
    actor.admin()?;
    let tx = store
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    validate_actor(&tx, actor)?;
    Ok(tx)
}

fn view(tx: &Transaction<'_>, id: Uuid) -> Result<LettaServerView> {
    let row: Option<(String, String, bool, i64)> = tx
        .query_row(
            "SELECT name,base_url,api_key_encrypted IS NOT NULL,created_at FROM letta_servers WHERE id=?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(storage)?;
    let (name, base_url, has_key, created_at) = row.ok_or(Error::NotFound)?;
    Ok(LettaServerView {
        id,
        name,
        base_url,
        has_key,
        created_at,
    })
}

fn name_taken(tx: &Transaction<'_>, name: &str, except: &str) -> Result<bool> {
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM letta_servers WHERE name=?1 AND id<>?2)",
        params![name, except],
        |r| r.get(0),
    )
    .map_err(storage)
}

impl OrgStore {
    pub fn letta_overview(&self, actor: &Principal) -> Result<LettaOverview> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let servers = {
            let mut statement = tx
                .prepare("SELECT id FROM letta_servers ORDER BY name,id")
                .map_err(storage)?;
            let ids = statement
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?;
            ids.into_iter()
                .map(|id| view(&tx, uuid(id)?))
                .collect::<Result<Vec<_>>>()?
        };
        let rows = {
            let mut statement = tx
                .prepare("SELECT server_id,subject_kind,subject_id,access FROM letta_links ORDER BY server_id,subject_kind,subject_id")
                .map_err(storage)?;
            statement
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let links = rows
            .into_iter()
            .map(|(server, kind, subject, access)| {
                Ok(LettaLink {
                    server_id: uuid(server)?,
                    subject: LettaSubject::from_key(&kind)?,
                    subject_id: uuid(subject)?,
                    access: LettaAccess::from_key(&access)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(LettaOverview { servers, links })
    }

    pub fn create_letta_server(
        &mut self,
        actor: &Principal,
        name: &str,
        base_url: &str,
        api_key: Option<&Secret>,
    ) -> Result<LettaServerView> {
        let name = validate_name(name)?;
        let base_url = validate_base_url(base_url)?;
        if let Some(key) = api_key {
            validate_key(key)?;
        }
        let id = Uuid::new_v4();
        let sealed = api_key
            .map(|key| self.key.seal(key, id.to_string().as_bytes()))
            .transpose()?;
        let tx = admin_tx(self, actor)?;
        let count: i64 = tx
            .query_row("SELECT COUNT(*) FROM letta_servers", [], |r| r.get(0))
            .map_err(storage)?;
        if count >= MAX_SERVERS {
            return Err(Error::InvalidInput);
        }
        if name_taken(&tx, &name, "")? {
            return Err(Error::Conflict);
        }
        tx.execute(
            "INSERT INTO letta_servers(id,name,base_url,api_key_encrypted,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![id.to_string(), name, base_url, sealed, now()?],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "letta.server_created",
            &id.to_string(),
        )?;
        let created = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(created)
    }

    pub fn update_letta_server(
        &mut self,
        actor: &Principal,
        id: Uuid,
        name: Option<&str>,
        base_url: Option<&str>,
        key: LettaKeyChange,
    ) -> Result<LettaServerView> {
        let name = name.map(validate_name).transpose()?;
        let base_url = base_url.map(validate_base_url).transpose()?;
        if let LettaKeyChange::Set(key) = &key {
            validate_key(key)?;
        }
        let sealed = match &key {
            LettaKeyChange::Set(key) => Some(self.key.seal(key, id.to_string().as_bytes())?),
            _ => None,
        };
        let tx = admin_tx(self, actor)?;
        view(&tx, id)?;
        if let Some(name) = &name {
            if name_taken(&tx, name, &id.to_string())? {
                return Err(Error::Conflict);
            }
            tx.execute(
                "UPDATE letta_servers SET name=?2 WHERE id=?1",
                params![id.to_string(), name],
            )
            .map_err(storage)?;
        }
        if let Some(base_url) = &base_url {
            tx.execute(
                "UPDATE letta_servers SET base_url=?2 WHERE id=?1",
                params![id.to_string(), base_url],
            )
            .map_err(storage)?;
        }
        match key {
            LettaKeyChange::Keep => {}
            LettaKeyChange::Clear => {
                tx.execute(
                    "UPDATE letta_servers SET api_key_encrypted=NULL WHERE id=?1",
                    [id.to_string()],
                )
                .map_err(storage)?;
            }
            LettaKeyChange::Set(_) => {
                tx.execute(
                    "UPDATE letta_servers SET api_key_encrypted=?2 WHERE id=?1",
                    params![id.to_string(), sealed],
                )
                .map_err(storage)?;
            }
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "letta.server_updated",
            &id.to_string(),
        )?;
        let updated = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(updated)
    }

    /// The server's links go with it.
    pub fn delete_letta_server(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        let tx = admin_tx(self, actor)?;
        if tx
            .execute("DELETE FROM letta_servers WHERE id=?1", [id.to_string()])
            .map_err(storage)?
            != 1
        {
            return Err(Error::NotFound);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "letta.server_deleted",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }

    /// Replaces every link of one agent or department.
    pub fn set_letta_links(
        &mut self,
        actor: &Principal,
        subject: LettaSubject,
        subject_id: Uuid,
        links: &[LettaLinkInput],
    ) -> Result<()> {
        if links.len() > MAX_LINKS {
            return Err(Error::InvalidInput);
        }
        let mut seen = std::collections::HashSet::new();
        if !links.iter().all(|l| seen.insert(l.server_id)) {
            return Err(Error::InvalidInput);
        }
        let tx = admin_tx(self, actor)?;
        match subject {
            LettaSubject::Agent => {
                profiles::resolve_agent(&tx, Some(subject_id))?;
            }
            LettaSubject::Department => {
                let known: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM organization_departments WHERE id=?1)",
                        [subject_id.to_string()],
                        |r| r.get(0),
                    )
                    .map_err(storage)?;
                if !known {
                    return Err(Error::NotFound);
                }
            }
        }
        tx.execute(
            "DELETE FROM letta_links WHERE subject_kind=?1 AND subject_id=?2",
            params![subject.key(), subject_id.to_string()],
        )
        .map_err(storage)?;
        for link in links {
            view(&tx, link.server_id)?;
            tx.execute(
                "INSERT INTO letta_links(server_id,subject_kind,subject_id,access) VALUES(?1,?2,?3,?4)",
                params![
                    link.server_id.to_string(),
                    subject.key(),
                    subject_id.to_string(),
                    link.access.key()
                ],
            )
            .map_err(storage)?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "letta.links_set",
            &format!("{}:{subject_id}", subject.key()),
        )?;
        tx.commit().map_err(storage)
    }

    /// Servers one agent may use: its own links plus those of its departments, the stronger
    /// access winning. Internal use for the runner; it carries no key.
    pub fn effective_letta_servers(&self, agent: Uuid) -> Result<Vec<LettaEffectiveServer>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT s.id,s.name,s.base_url,MAX(CASE l.access WHEN 'read_write' THEN 2 ELSE 1 END) \
                 FROM letta_links l JOIN letta_servers s ON s.id=l.server_id \
                 WHERE (l.subject_kind='agent' AND l.subject_id=?1) \
                    OR (l.subject_kind='department' AND l.subject_id IN \
                        (SELECT department_id FROM organization_department_members WHERE agent_id=?1)) \
                 GROUP BY s.id ORDER BY s.name,s.id",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map([agent.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        rows.into_iter()
            .map(|(id, name, base_url, level)| {
                Ok(LettaEffectiveServer {
                    server_id: uuid(id)?,
                    name,
                    base_url,
                    access: if level == 2 {
                        LettaAccess::ReadWrite
                    } else {
                        LettaAccess::Read
                    },
                })
            })
            .collect()
    }

    /// The same for an administrator asking about an existing agent.
    pub fn letta_effective_for(
        &self,
        actor: &Principal,
        agent: Uuid,
    ) -> Result<Vec<LettaEffectiveServer>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        profiles::resolve_agent(&tx, Some(agent))?;
        drop(tx);
        self.effective_letta_servers(agent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{DriverKind, Role, Scope};

    #[test]
    fn department_links_reach_members_and_the_key_never_leaves() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Letta", "owner", &Secret::new("owner password 123".into()))
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = db.authenticate(&member_token).unwrap();
        let profile = db
            .create_profile(&owner, "mock", DriverKind::Mock, false)
            .unwrap();
        let inside = db.create_agent(&owner, "inside", profile.id).unwrap().id;
        let outside = db.create_agent(&owner, "outside", profile.id).unwrap().id;
        let department = db
            .create_department(&owner, "key-1", "Team", "")
            .unwrap()
            .id;
        db.set_department_members(&owner, department, &[inside], 0)
            .unwrap();

        let key = Secret::new("sk-letta-secret-value".into());
        assert!(matches!(
            db.create_letta_server(&member, "Memory", "https://letta.example.com", None),
            Err(Error::Forbidden)
        ));
        assert!(
            db.create_letta_server(&owner, "Bad", "http://letta.example.com", None)
                .is_err()
        );
        let server = db
            .create_letta_server(&owner, "Memory", "https://letta.example.com/", Some(&key))
            .unwrap();
        assert!(server.has_key);
        assert_eq!(server.base_url, "https://letta.example.com");
        assert!(matches!(
            db.create_letta_server(&owner, "memory", "https://other.example.com", None),
            Err(Error::Conflict)
        ));

        db.set_letta_links(
            &owner,
            LettaSubject::Department,
            department,
            &[LettaLinkInput {
                server_id: server.id,
                access: LettaAccess::Read,
            }],
        )
        .unwrap();
        let reach = db.effective_letta_servers(inside).unwrap();
        assert_eq!(reach.len(), 1);
        assert_eq!(reach[0].access, LettaAccess::Read);
        assert!(db.effective_letta_servers(outside).unwrap().is_empty());

        db.set_letta_links(
            &owner,
            LettaSubject::Agent,
            inside,
            &[LettaLinkInput {
                server_id: server.id,
                access: LettaAccess::ReadWrite,
            }],
        )
        .unwrap();
        let reach = db.effective_letta_servers(inside).unwrap();
        assert_eq!(reach.len(), 1);
        assert_eq!(reach[0].access, LettaAccess::ReadWrite);

        let overview = db.letta_overview(&owner).unwrap();
        assert_eq!(overview.links.len(), 2);
        let shown = format!(
            "{overview:?}{reach:?}{}{}",
            serde_json::to_string(&overview).unwrap(),
            serde_json::to_string(&reach).unwrap()
        );
        assert!(!shown.contains("sk-letta-secret-value"));
        assert!(matches!(db.letta_overview(&member), Err(Error::Forbidden)));

        db.update_letta_server(&owner, server.id, None, None, LettaKeyChange::Clear)
            .unwrap();
        assert!(!db.letta_overview(&owner).unwrap().servers[0].has_key);
        db.delete_letta_server(&owner, server.id).unwrap();
        assert!(db.effective_letta_servers(inside).unwrap().is_empty());
        assert!(db.letta_overview(&owner).unwrap().links.is_empty());
    }
}
