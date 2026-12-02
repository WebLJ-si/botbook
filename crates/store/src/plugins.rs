//! Claude Code and Codex plugins and their links to agents and departments. Administrators only.
//! The server stores a validated reference and never fetches or runs a plugin; installing it in
//! the provider CLI is not automated.
use super::{OrgStore, audit, now, profiles, storage, uuid, validate_actor};
use botbook_core::plugins::*;
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

/// Fields to change; None keeps the stored value.
#[derive(Default)]
pub struct PluginChange<'a> {
    pub name: Option<&'a str>,
    pub provider: Option<PluginProvider>,
    pub source: Option<&'a str>,
    pub note: Option<&'a str>,
    pub enabled: Option<bool>,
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

fn view(tx: &Transaction<'_>, id: Uuid) -> Result<PluginView> {
    let row: Option<(String, String, String, String, bool, i64)> = tx
        .query_row(
            "SELECT name,provider,source,note,enabled,created_at FROM plugins WHERE id=?1",
            [id.to_string()],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()
        .map_err(storage)?;
    let (name, provider, source, note, enabled, created_at) = row.ok_or(Error::NotFound)?;
    Ok(PluginView {
        id,
        name,
        provider: PluginProvider::from_key(&provider)?,
        source,
        note,
        enabled,
        created_at,
    })
}

fn name_taken(tx: &Transaction<'_>, name: &str, except: &str) -> Result<bool> {
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM plugins WHERE name=?1 AND id<>?2)",
        params![name, except],
        |r| r.get(0),
    )
    .map_err(storage)
}

impl OrgStore {
    pub fn plugin_overview(&self, actor: &Principal) -> Result<PluginOverview> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let ids = {
            let mut statement = tx
                .prepare("SELECT id FROM plugins ORDER BY name,id")
                .map_err(storage)?;
            statement
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let plugins = ids
            .into_iter()
            .map(|id| view(&tx, uuid(id)?))
            .collect::<Result<Vec<_>>>()?;
        let rows = {
            let mut statement = tx
                .prepare("SELECT plugin_id,subject_kind,subject_id FROM plugin_links ORDER BY plugin_id,subject_kind,subject_id")
                .map_err(storage)?;
            statement
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let links = rows
            .into_iter()
            .map(|(plugin, kind, subject)| {
                Ok(PluginLink {
                    plugin_id: uuid(plugin)?,
                    subject: PluginSubject::from_key(&kind)?,
                    subject_id: uuid(subject)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(PluginOverview { plugins, links })
    }

    pub fn create_plugin(
        &mut self,
        actor: &Principal,
        name: &str,
        provider: PluginProvider,
        source: &str,
        note: &str,
        enabled: bool,
    ) -> Result<PluginView> {
        let name = validate_name(name)?;
        let source = validate_source(source)?;
        let note = validate_note(note)?;
        let id = Uuid::new_v4();
        let tx = admin_tx(self, actor)?;
        let count: i64 = tx
            .query_row("SELECT COUNT(*) FROM plugins", [], |r| r.get(0))
            .map_err(storage)?;
        if count >= MAX_PLUGINS {
            return Err(Error::InvalidInput);
        }
        if name_taken(&tx, &name, "")? {
            return Err(Error::Conflict);
        }
        tx.execute(
            "INSERT INTO plugins(id,name,provider,source,note,enabled,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![id.to_string(), name, provider.key(), source, note, enabled, now()?],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "plugin.created",
            &id.to_string(),
        )?;
        let created = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(created)
    }

    pub fn update_plugin(
        &mut self,
        actor: &Principal,
        id: Uuid,
        change: PluginChange<'_>,
    ) -> Result<PluginView> {
        let name = change.name.map(validate_name).transpose()?;
        let source = change.source.map(validate_source).transpose()?;
        let note = change.note.map(validate_note).transpose()?;
        let tx = admin_tx(self, actor)?;
        let current = view(&tx, id)?;
        let name = name.unwrap_or(current.name);
        if name_taken(&tx, &name, &id.to_string())? {
            return Err(Error::Conflict);
        }
        tx.execute(
            "UPDATE plugins SET name=?2,provider=?3,source=?4,note=?5,enabled=?6 WHERE id=?1",
            params![
                id.to_string(),
                name,
                change.provider.unwrap_or(current.provider).key(),
                source.unwrap_or(current.source),
                note.unwrap_or(current.note),
                change.enabled.unwrap_or(current.enabled)
            ],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "plugin.updated",
            &id.to_string(),
        )?;
        let updated = view(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(updated)
    }

    /// The plugin's links go with it.
    pub fn delete_plugin(&mut self, actor: &Principal, id: Uuid) -> Result<()> {
        let tx = admin_tx(self, actor)?;
        tx.execute(
            "DELETE FROM plugin_links WHERE plugin_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        if tx
            .execute("DELETE FROM plugins WHERE id=?1", [id.to_string()])
            .map_err(storage)?
            != 1
        {
            return Err(Error::NotFound);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "plugin.deleted",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)
    }

    /// Replaces every plugin link of one agent or department.
    pub fn set_plugin_links(
        &mut self,
        actor: &Principal,
        subject: PluginSubject,
        subject_id: Uuid,
        plugin_ids: &[Uuid],
    ) -> Result<()> {
        if plugin_ids.len() > MAX_PLUGIN_LINKS {
            return Err(Error::InvalidInput);
        }
        let mut seen = std::collections::HashSet::new();
        if !plugin_ids.iter().all(|id| seen.insert(*id)) {
            return Err(Error::InvalidInput);
        }
        let tx = admin_tx(self, actor)?;
        match subject {
            PluginSubject::Agent => {
                profiles::resolve_agent(&tx, Some(subject_id))?;
            }
            PluginSubject::Department => {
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
            "DELETE FROM plugin_links WHERE subject_kind=?1 AND subject_id=?2",
            params![subject.key(), subject_id.to_string()],
        )
        .map_err(storage)?;
        for plugin in plugin_ids {
            view(&tx, *plugin)?;
            tx.execute(
                "INSERT INTO plugin_links(plugin_id,subject_kind,subject_id) VALUES(?1,?2,?3)",
                params![plugin.to_string(), subject.key(), subject_id.to_string()],
            )
            .map_err(storage)?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "plugin.links_set",
            &format!("{}:{subject_id}", subject.key()),
        )?;
        tx.commit().map_err(storage)
    }

    /// Plugins one agent should have: its own links plus those of its departments, enabled only,
    /// and only those of the provider its profile uses when that is Claude Code or Codex.
    /// Internal use for the runner; nothing here installs or runs a plugin.
    pub fn effective_plugins(&self, agent: Uuid) -> Result<Vec<EffectivePlugin>> {
        let driver: Option<String> = self
            .conn
            .query_row(
                "SELECT p.kind FROM agents a JOIN profiles p ON p.id=a.profile_id WHERE a.id=?1",
                [agent.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        let provider = driver
            .as_deref()
            .and_then(PluginProvider::of_driver)
            .map(PluginProvider::key);
        let mut statement = self
            .conn
            .prepare(
                "SELECT DISTINCT g.name,g.provider,g.source FROM plugin_links l JOIN plugins g ON g.id=l.plugin_id \
                 WHERE g.enabled=1 AND (?2 IS NULL OR g.provider=?2) \
                   AND ((l.subject_kind='agent' AND l.subject_id=?1) \
                     OR (l.subject_kind='department' AND l.subject_id IN \
                         (SELECT department_id FROM organization_department_members WHERE agent_id=?1))) \
                 ORDER BY g.name,g.id",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![agent.to_string(), provider], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(storage)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(storage)?;
        rows.into_iter()
            .map(|(name, provider, source)| {
                Ok(EffectivePlugin {
                    name,
                    provider: PluginProvider::from_key(&provider)?,
                    source,
                })
            })
            .collect()
    }

    /// The same for an administrator asking about an existing agent.
    pub fn plugins_effective_for(
        &self,
        actor: &Principal,
        agent: Uuid,
    ) -> Result<Vec<EffectivePlugin>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        profiles::resolve_agent(&tx, Some(agent))?;
        drop(tx);
        self.effective_plugins(agent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{DriverKind, Role, Scope, Secret};

    #[test]
    fn department_links_reach_members_and_disabled_or_foreign_plugins_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "Plugins",
                "owner",
                &Secret::new("owner password 123".into()),
            )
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
        let claude = db
            .create_profile(&owner, "claude", DriverKind::ClaudeCli, false)
            .unwrap();
        let mock = db
            .create_profile(&owner, "mock", DriverKind::Mock, false)
            .unwrap();
        let inside = db.create_agent(&owner, "inside", claude.id).unwrap().id;
        let outside = db.create_agent(&owner, "outside", claude.id).unwrap().id;
        let plain = db.create_agent(&owner, "plain", mock.id).unwrap().id;
        let department = db
            .create_department(&owner, "key-1", "Team", "")
            .unwrap()
            .id;
        db.set_department_members(&owner, department, &[inside, plain], 0)
            .unwrap();

        assert!(matches!(
            db.create_plugin(
                &owner,
                "Bad",
                PluginProvider::Codex,
                "a b; rm -rf",
                "",
                true
            ),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            db.create_plugin(
                &member,
                "Docs",
                PluginProvider::ClaudeCode,
                "docs@market",
                "",
                true
            ),
            Err(Error::Forbidden)
        ));
        let docs = db
            .create_plugin(
                &owner,
                "Docs",
                PluginProvider::ClaudeCode,
                "docs@market",
                "",
                true,
            )
            .unwrap();
        let other = db
            .create_plugin(
                &owner,
                "Other",
                PluginProvider::Codex,
                "https://github.com/owner/other.git",
                "note",
                true,
            )
            .unwrap();
        let off = db
            .create_plugin(
                &owner,
                "Off",
                PluginProvider::ClaudeCode,
                "owner/off",
                "",
                false,
            )
            .unwrap();
        assert!(matches!(
            db.create_plugin(&owner, "docs", PluginProvider::Codex, "x", "", true),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            db.update_plugin(
                &owner,
                docs.id,
                PluginChange {
                    source: Some("--flag"),
                    ..Default::default()
                }
            ),
            Err(Error::InvalidInput)
        ));

        db.set_plugin_links(
            &owner,
            PluginSubject::Department,
            department,
            &[docs.id, other.id, off.id],
        )
        .unwrap();
        assert!(matches!(
            db.set_plugin_links(&member, PluginSubject::Agent, outside, &[docs.id]),
            Err(Error::Forbidden)
        ));
        fn names(db: &OrgStore, agent: Uuid) -> Vec<String> {
            db.effective_plugins(agent)
                .unwrap()
                .into_iter()
                .map(|p| p.name)
                .collect()
        }
        // A Claude Code agent in the department gets the enabled Claude Code plugin only.
        assert_eq!(names(&db, inside), ["Docs"]);
        assert!(names(&db, outside).is_empty());
        // A profile with no plugin provider is not filtered by provider.
        assert_eq!(names(&db, plain), ["Docs", "Other"]);

        db.update_plugin(
            &owner,
            off.id,
            PluginChange {
                enabled: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(names(&db, inside), ["Docs", "Off"]);
        db.set_plugin_links(&owner, PluginSubject::Agent, inside, &[docs.id])
            .unwrap();
        assert_eq!(names(&db, inside), ["Docs", "Off"]);
        db.update_plugin(
            &owner,
            docs.id,
            PluginChange {
                enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(names(&db, inside), ["Off"]);

        assert_eq!(db.plugin_overview(&owner).unwrap().links.len(), 4);
        assert!(matches!(db.plugin_overview(&member), Err(Error::Forbidden)));
        db.delete_plugin(&owner, off.id).unwrap();
        assert_eq!(db.plugin_overview(&owner).unwrap().links.len(), 3);
        assert!(names(&db, inside).is_empty());
    }
}
