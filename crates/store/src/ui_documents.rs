//! Transactional, audited UI configuration, with read-only fallback to legacy JSON files.
use super::{OrgStore, audit, storage, validate_actor};
use botbook_core::{Error, Principal, Result, Uuid};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Clone, Copy)]
pub enum UiDocument {
    Catalog,
    Vaults,
    AgentSettings,
    AgentDashboard(Uuid),
    UserPasskeys(Uuid),
    /// Tasks of one session which an administrator sent in setup-builder mode.
    SetupBuilder(Uuid),
}

#[derive(Default, Serialize, serde::Deserialize)]
pub struct AgentSettings {
    pub efforts: HashMap<Uuid, String>,
    pub models: HashMap<Uuid, String>,
    /// Per agent, the model to use on each backup profile.
    #[serde(default)]
    pub backup_models: HashMap<Uuid, HashMap<Uuid, String>>,
    /// Agents without web access; every other agent has it.
    #[serde(default)]
    pub web_off: HashSet<Uuid>,
    /// An administrator's choice about page reading; without one it depends on vault access.
    #[serde(default)]
    pub web_fetch: HashMap<Uuid, bool>,
}

impl UiDocument {
    fn key(self) -> String {
        match self {
            Self::Catalog => "catalog".into(),
            Self::Vaults => "vaults".into(),
            Self::AgentSettings => "agent_settings".into(),
            Self::AgentDashboard(id) => format!("agent_dashboard:{id}"),
            Self::UserPasskeys(id) => format!("user_passkeys:{id}"),
            Self::SetupBuilder(session) => format!("setup_builder:{session}"),
        }
    }

    pub(super) fn load(self, tx: &Transaction<'_>, folder: &Path) -> Result<Option<Value>> {
        if let Self::AgentDashboard(id) = self {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                    [id.to_string()],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if !exists {
                return Err(Error::NotFound);
            }
        }
        let saved: Option<String> = tx
            .query_row(
                "SELECT document FROM ui_documents WHERE key=?1",
                [self.key()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(saved) = saved {
            return serde_json::from_str(&saved).map(Some).map_err(storage);
        }
        fn legacy(folder: &Path, name: &str) -> Result<Option<Value>> {
            match std::fs::read(folder.join(name)) {
                Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(storage),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(_) => Err(Error::Storage),
            }
        }
        match self {
            Self::Catalog => legacy(folder, "catalog.json"),
            Self::Vaults => legacy(folder, "obsidian_vaults.json"),
            Self::AgentSettings => {
                let efforts = legacy(folder, "agent_effort.json")?;
                let models = legacy(folder, "agent_models.json")?;
                if efforts.is_none() && models.is_none() {
                    return Ok(None);
                }
                Ok(Some(json!({
                    "efforts": efforts.unwrap_or_else(|| json!({})),
                    "models": models.unwrap_or_else(|| json!({})),
                })))
            }
            Self::AgentDashboard(id) => legacy(folder, &format!("agent_dashboards/{id}.json")),
            Self::SetupBuilder(_) => Ok(None),
            Self::UserPasskeys(id) => {
                let Some(items) = legacy(folder, "passkeys.json")? else {
                    return Ok(None);
                };
                let items = items.as_array().ok_or(Error::Storage)?;
                Ok(Some(Value::Array(
                    items
                        .iter()
                        .filter(|item| {
                            item.get("user_id").and_then(Value::as_str)
                                == Some(id.to_string().as_str())
                        })
                        .cloned()
                        .collect(),
                )))
            }
        }
    }
}

impl OrgStore {
    pub fn ui_document<T: DeserializeOwned + Default>(
        &self,
        actor: &Principal,
        key: UiDocument,
    ) -> Result<T> {
        if let UiDocument::UserPasskeys(user) = key
            && user != actor.user_id
        {
            return Err(Error::Forbidden);
        }
        actor.read(false)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        decode(key.load(&tx, &self.folder)?)
    }

    /// Serialize read/modify/write with current authorization and the content-free audit entry.
    pub fn update_ui_document<T: DeserializeOwned + Default + Serialize, R>(
        &mut self,
        actor: &Principal,
        key: UiDocument,
        update: impl FnOnce(&mut T) -> Result<R>,
    ) -> Result<R> {
        if let UiDocument::UserPasskeys(user) = key {
            if user != actor.user_id {
                return Err(Error::Forbidden);
            }
            actor.write()?;
        } else {
            actor.admin()?;
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let stored = key.load(&tx, &self.folder)?;
        let entries = stored
            .as_ref()
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let mut document: T = decode(stored)?;
        let result = update(&mut document)?;
        let encoded = serde_json::to_string(&document).map_err(storage)?;
        if let UiDocument::UserPasskeys(user) = key {
            let left: Vec<Value> = serde_json::from_str(&encoded).map_err(storage)?;
            if left.len() < entries {
                super::trusted_devices::forget(&tx, user)?;
            }
        }
        tx.execute("INSERT INTO ui_documents(key,document) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET document=excluded.document",
            params![key.key(), encoded]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "ui_document.updated",
            &key.key(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    /// Worker-only settings read; not exposed as an unauthenticated API.
    pub fn worker_agent_settings(&self) -> Result<AgentSettings> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        decode(UiDocument::AgentSettings.load(&tx, &self.folder)?)
    }

    /// Authentication-only lookup after resolving a username in this organization.
    pub fn worker_user_passkeys<T: DeserializeOwned + Default>(&self, user: Uuid) -> Result<T> {
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        decode(UiDocument::UserPasskeys(user).load(&tx, &self.folder)?)
    }
}

/// Whether the user has a registered passkey.
pub(super) fn has_passkey(tx: &Transaction<'_>, folder: &Path, user: Uuid) -> Result<bool> {
    let keys: Vec<Value> = decode(UiDocument::UserPasskeys(user).load(tx, folder)?)?;
    Ok(!keys.is_empty())
}

fn decode<T: DeserializeOwned + Default>(value: Option<Value>) -> Result<T> {
    match value {
        Some(value) => serde_json::from_value(value).map_err(storage),
        None => Ok(T::default()),
    }
}

/// Import legacy configuration before committing schema57, so an immediate online backup is complete.
pub(super) fn import_legacy(tx: &Transaction<'_>, folder: &Path) -> Result<()> {
    let mut keys = vec![
        UiDocument::Catalog,
        UiDocument::Vaults,
        UiDocument::AgentSettings,
    ];
    let mut statement = tx
        .prepare("SELECT id FROM agents ORDER BY id")
        .map_err(storage)?;
    let agents = statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(storage)?;
    for agent in agents {
        keys.push(UiDocument::AgentDashboard(super::uuid(
            agent.map_err(storage)?,
        )?));
    }
    let mut users = tx
        .prepare("SELECT id FROM users ORDER BY id")
        .map_err(storage)?;
    for user in users
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(storage)?
    {
        keys.push(UiDocument::UserPasskeys(super::uuid(
            user.map_err(storage)?,
        )?));
    }
    for key in keys {
        if let Some(value) = key.load(tx, folder)? {
            tx.execute(
                "INSERT INTO ui_documents(key,document) VALUES(?1,?2)",
                params![key.key(), serde_json::to_string(&value).map_err(storage)?],
            )
            .map_err(storage)?;
            audit(tx, "system", "ui_document.imported", &key.key())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope, Secret};

    #[test]
    fn ui_documents_preserve_concurrent_updates_and_roll_back_rejected_mutations() {
        let (_dir, store, org, token) = crate::tests::fixture();
        let db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        std::fs::write(db.folder.join("catalog.json"), b"[\"legacy\"]").unwrap();
        let before = db.verify_audit().unwrap();
        let mut threads = Vec::new();
        for index in 0..8 {
            let store = store.clone();
            let owner = owner.clone();
            threads.push(std::thread::spawn(move || {
                store
                    .open(org)
                    .unwrap()
                    .update_ui_document(&owner, UiDocument::Catalog, |items: &mut Vec<String>| {
                        items.push(index.to_string());
                        Ok(())
                    })
                    .unwrap();
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        let mut db = store.open(org).unwrap();
        let items: Vec<String> = db.ui_document(&owner, UiDocument::Catalog).unwrap();
        assert_eq!(items.len(), 9);
        assert_eq!(db.verify_audit().unwrap(), before + 8);
        assert!(matches!(
            db.update_ui_document(&owner, UiDocument::Catalog, |items: &mut Vec<String>| {
                items.clear();
                Err::<(), _>(Error::InvalidInput)
            }),
            Err(Error::InvalidInput)
        ));
        assert_eq!(
            db.ui_document::<Vec<String>>(&owner, UiDocument::Catalog)
                .unwrap(),
            items
        );
        assert_eq!(db.verify_audit().unwrap(), before + 8);
        let member_token = db
            .create_user(
                &owner,
                "settings-member",
                &Secret::new("member test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = db.authenticate(&member_token).unwrap();
        assert!(matches!(
            db.update_ui_document(&member, UiDocument::Catalog, |_: &mut Vec<String>| Ok(())),
            Err(Error::Forbidden)
        ));
        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [owner.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.ui_document::<Vec<String>>(&owner, UiDocument::Catalog),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            db.update_ui_document(&owner, UiDocument::Catalog, |_: &mut Vec<String>| Ok(())),
            Err(Error::Unauthorized)
        ));
    }

    #[test]
    fn migration57_imports_untouched_legacy_documents_before_online_backup() {
        let (dir, store, org, token) = crate::tests::fixture();
        let db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let agent = db.agents(&owner).unwrap()[0].id;
        let folder = db.folder.clone();
        std::fs::write(folder.join("catalog.json"), br#"["old catalog"]"#).unwrap();
        std::fs::write(folder.join("obsidian_vaults.json"), b"{\"vaults\":[]}").unwrap();
        std::fs::write(
            folder.join("agent_effort.json"),
            json!({agent.to_string(): "high"}).to_string(),
        )
        .unwrap();
        std::fs::create_dir(folder.join("agent_dashboards")).unwrap();
        std::fs::write(
            folder.join(format!("agent_dashboards/{agent}.json")),
            b"{\"code\":\"old\"}",
        )
        .unwrap();
        std::fs::write(
            folder.join("passkeys.json"),
            json!([{"user_id":owner.user_id,"id":"legacy-public-key"}]).to_string(),
        )
        .unwrap();
        db.conn
            .execute_batch("DROP TABLE ui_documents; DROP TABLE user_profile_access; ALTER TABLE user_access_rules DROP COLUMN max_account_percent; ALTER TABLE user_access_rules DROP COLUMN all_profiles; PRAGMA user_version=56;")
            .unwrap();
        drop(db);
        let db = store.open(org).unwrap();
        let backup = dir.path().join("migration57-backup.sqlite3");
        db.backup(&backup).unwrap();
        let saved = rusqlite::Connection::open(backup).unwrap();
        let count: i64 = saved
            .query_row("SELECT COUNT(*) FROM ui_documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 5);
        assert_eq!(
            db.ui_document::<Vec<String>>(&owner, UiDocument::Catalog)
                .unwrap(),
            vec!["old catalog"]
        );
        assert_eq!(
            db.worker_agent_settings()
                .unwrap()
                .efforts
                .get(&agent)
                .unwrap(),
            "high"
        );
        std::fs::remove_file(folder.join("catalog.json")).unwrap();
        assert_eq!(
            db.ui_document::<Vec<String>>(&owner, UiDocument::Catalog)
                .unwrap(),
            vec!["old catalog"]
        );
        let version: i64 = saved
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, crate::SCHEMA_VERSION);
    }

    #[test]
    fn personal_passkey_documents_are_own_user_only_and_missing_schema57_fails_closed() {
        let (_dir, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "personal-settings",
                &Secret::new("member test password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = db.authenticate(&member_token).unwrap();
        db.update_ui_document(
            &member,
            UiDocument::UserPasskeys(member.user_id),
            |items: &mut Vec<String>| {
                items.push("public credential".into());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            db.ui_document::<Vec<String>>(&member, UiDocument::UserPasskeys(member.user_id))
                .unwrap(),
            vec!["public credential"]
        );
        assert!(matches!(
            db.ui_document::<Vec<String>>(&owner, UiDocument::UserPasskeys(member.user_id)),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.update_ui_document(
                &member,
                UiDocument::UserPasskeys(owner.user_id),
                |_: &mut Vec<String>| Ok(())
            ),
            Err(Error::Forbidden)
        ));
        db.conn.execute_batch("DROP TABLE ui_documents;").unwrap();
        drop(db);
        assert!(matches!(
            store.open(org),
            Err(Error::MigrationCompatibility)
        ));
    }

    #[test]
    fn ui_settings_survive_online_backup_and_ignore_legacy_after_first_update() {
        let (dir, store, org, token) = crate::tests::fixture();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let agent = db.agents(&owner).unwrap()[0].id;
        std::fs::write(
            db.folder.join("agent_effort.json"),
            json!({agent.to_string(): "high"}).to_string(),
        )
        .unwrap();
        db.update_ui_document(
            &owner,
            UiDocument::AgentSettings,
            |settings: &mut AgentSettings| {
                assert_eq!(settings.efforts.get(&agent).unwrap(), "high");
                settings.models.insert(agent, "test-model".into());
                Ok(())
            },
        )
        .unwrap();
        std::fs::write(db.folder.join("agent_effort.json"), b"corrupt").unwrap();
        assert_eq!(
            db.worker_agent_settings()
                .unwrap()
                .models
                .get(&agent)
                .unwrap(),
            "test-model"
        );
        let missing = UiDocument::AgentDashboard(Uuid::new_v4());
        assert!(matches!(
            db.ui_document::<Value>(&owner, missing),
            Err(Error::NotFound)
        ));
        let backup = dir.path().join("settings-backup.sqlite3");
        db.backup(&backup).unwrap();
        let restored = rusqlite::Connection::open(backup).unwrap();
        let count: i64 = restored
            .query_row("SELECT COUNT(*) FROM ui_documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }
}
