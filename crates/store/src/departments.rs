//! Tenant-local department metadata. Department membership is descriptive only.
use super::{OrgStore, audit, storage, uuid, validate_actor};
use botbook_auth::digest;
use botbook_core::{Error, Principal, Result, Uuid, departments::Department};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

const NAME_BYTES: usize = 200;
const DESCRIPTION_BYTES: usize = 1024;
const KEY_BYTES: usize = 128;

fn validate_text(value: &str, max: usize, allow_empty: bool) -> Result<()> {
    if value.len() > max
        || (!allow_empty && value.trim().is_empty())
        || value.chars().any(char::is_control)
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn members(tx: &Transaction<'_>, id: Uuid) -> Result<Vec<Uuid>> {
    let mut statement = tx
        .prepare(
            "SELECT agent_id FROM organization_department_members WHERE department_id=?1 ORDER BY agent_id",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([id.to_string()], |row| row.get::<_, String>(0))
        .map_err(storage)?;
    rows.map(|row| uuid(row.map_err(storage)?)).collect()
}

fn load(tx: &Transaction<'_>, id: Uuid) -> Result<Department> {
    let row: Option<(String, String, i64)> = tx
        .query_row(
            "SELECT name,description,revision FROM organization_departments WHERE id=?1",
            [id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(storage)?;
    let (name, description, revision) = row.ok_or(Error::NotFound)?;
    Ok(Department {
        id,
        name,
        description,
        revision,
        members: members(tx, id)?,
    })
}

fn transaction<'a>(
    store: &'a mut OrgStore,
    actor: &Principal,
    write: bool,
) -> Result<Transaction<'a>> {
    if write {
        actor.admin()?;
        let tx = store
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        Ok(tx)
    } else {
        actor.read(false)?;
        let tx = store.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        Ok(tx)
    }
}

impl OrgStore {
    /// Any authenticated organization reader may inspect department metadata.
    pub fn departments(&mut self, actor: &Principal) -> Result<Vec<Department>> {
        let tx = transaction(self, actor, false)?;
        let mut statement = tx
            .prepare("SELECT id FROM organization_departments ORDER BY name COLLATE NOCASE,id")
            .map_err(storage)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(storage)?;
        let ids = rows
            .map(|row| uuid(row.map_err(storage)?))
            .collect::<Result<Vec<_>>>()?;
        drop(statement);
        let values = ids
            .into_iter()
            .map(|id| load(&tx, id))
            .collect::<Result<Vec<_>>>()?;
        tx.commit().map_err(storage)?;
        Ok(values)
    }

    /// Create is idempotent by key and exact request body; a key cannot be reused for other data.
    pub fn create_department(
        &mut self,
        actor: &Principal,
        key: &str,
        name: &str,
        description: &str,
    ) -> Result<Department> {
        validate_text(key, KEY_BYTES, false)?;
        validate_text(name, NAME_BYTES, false)?;
        validate_text(description, DESCRIPTION_BYTES, true)?;
        let name = name.trim();
        let request_hash = digest(&serde_json::to_vec(&(name, description)).map_err(storage)?);
        let tx = transaction(self, actor, true)?;
        let replay: Option<(String, String)> = tx
            .query_row(
                "SELECT id,request_hash FROM organization_departments WHERE idempotency_key=?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((id, old_hash)) = replay {
            if old_hash != request_hash {
                return Err(Error::Conflict);
            }
            let value = load(&tx, uuid(id)?)?;
            tx.commit().map_err(storage)?;
            return Ok(value);
        }
        let name_taken: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM organization_departments WHERE name=?1 COLLATE NOCASE)",
                [name],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if name_taken {
            return Err(Error::Conflict);
        }
        let id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO organization_departments(id,name,description,revision,created_by,idempotency_key,request_hash) VALUES(?1,?2,?3,0,?4,?5,?6)",
            params![id.to_string(), name, description, actor.user_id.to_string(), key, request_hash],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "department.created",
            &id.to_string(),
        )?;
        let result = load(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn update_department(
        &mut self,
        actor: &Principal,
        id: Uuid,
        name: &str,
        description: &str,
        expected_revision: i64,
    ) -> Result<Department> {
        validate_text(name, NAME_BYTES, false)?;
        validate_text(description, DESCRIPTION_BYTES, true)?;
        if expected_revision < 0 || expected_revision == i64::MAX {
            return Err(Error::InvalidInput);
        }
        let name = name.trim();
        let tx = transaction(self, actor, true)?;
        let current = load(&tx, id)?;
        if current.revision != expected_revision {
            if current.name == name && current.description == description {
                tx.commit().map_err(storage)?;
                return Ok(current);
            }
            return Err(Error::Conflict);
        }
        if current.name == name && current.description == description {
            tx.commit().map_err(storage)?;
            return Ok(current);
        }
        let name_taken: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM organization_departments WHERE name=?1 COLLATE NOCASE AND id<>?2)",
                params![name, id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if name_taken {
            return Err(Error::Conflict);
        }
        if tx.execute(
            "UPDATE organization_departments SET name=?1,description=?2,revision=revision+1 WHERE id=?3 AND revision=?4",
            params![name, description, id.to_string(), expected_revision],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "department.updated",
            &id.to_string(),
        )?;
        let result = load(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn set_department_members(
        &mut self,
        actor: &Principal,
        id: Uuid,
        agents: &[Uuid],
        expected_revision: i64,
    ) -> Result<Department> {
        if agents.len() > botbook_core::MAX_ORGANIZATION_AGENTS
            || expected_revision < 0
            || expected_revision == i64::MAX
        {
            return Err(Error::InvalidInput);
        }
        let mut desired = agents.to_vec();
        desired.sort_unstable();
        desired.dedup();
        if desired.len() != agents.len() {
            return Err(Error::InvalidInput);
        }
        let tx = transaction(self, actor, true)?;
        let current = load(&tx, id)?;
        if current.members == desired {
            tx.commit().map_err(storage)?;
            return Ok(current);
        }
        if current.revision != expected_revision {
            return Err(Error::Conflict);
        }
        for agent in &desired {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
                    [agent.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if !exists {
                return Err(Error::NotFound);
            }
        }
        tx.execute(
            "DELETE FROM organization_department_members WHERE department_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        for agent in desired {
            tx.execute(
                "INSERT INTO organization_department_members(department_id,agent_id) VALUES(?1,?2)",
                params![id.to_string(), agent.to_string()],
            )
            .map_err(storage)?;
        }
        if tx.execute(
            "UPDATE organization_departments SET revision=revision+1 WHERE id=?1 AND revision=?2",
            params![id.to_string(), expected_revision],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "department.members_updated",
            &id.to_string(),
        )?;
        let result = load(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn delete_department(
        &mut self,
        actor: &Principal,
        id: Uuid,
        expected_revision: i64,
    ) -> Result<()> {
        if expected_revision < 0 {
            return Err(Error::InvalidInput);
        }
        let tx = transaction(self, actor, true)?;
        let current = load(&tx, id)?;
        if current.revision != expected_revision {
            return Err(Error::Conflict);
        }
        if !current.members.is_empty() {
            return Err(Error::Conflict);
        }
        if tx
            .execute(
                "DELETE FROM organization_departments WHERE id=?1 AND revision=?2",
                params![id.to_string(), expected_revision],
            )
            .map_err(storage)?
            != 1
        {
            return Err(Error::Conflict);
        }
        tx.execute(
            "DELETE FROM letta_links WHERE subject_kind='department' AND subject_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM plugin_links WHERE subject_kind='department' AND subject_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM sandbox_node_bindings WHERE target_kind='department' AND target_id=?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "department.deleted",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(())
    }
}
