//! Fixed-schema task results and organization-local natural-key collections.
use super::{OrgStore, audit, collaboration, event, now, storage, uuid, validate_actor};
use botbook_core::{
    AgentResultSchemaAssignment, Error, Principal, Result, ResultDocument, ResultFieldType,
    ResultSchema, ResultSchemaDefinition, TaskToolResult, Uuid,
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_RESULT_SCHEMA_BYTES: usize = 16 * 1024;
pub const MAX_RESULT_VALUE_BYTES: usize = 64 * 1024;
pub const MAX_RESULT_FIELDS: usize = 32;
pub const MAX_COLLECTION_PAGE: usize = 100;
pub const MAX_RESULT_SCHEMAS: i64 = 100;
pub const MAX_AGENT_RESULT_SCHEMAS: usize = 100;
pub const MAX_RESULT_DOCUMENTS: i64 = 10_000;
pub const MAX_RESULT_SUBMISSIONS_PER_SCHEMA: i64 = 100_000;

type TaskResultProvenance = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn validate_definition(definition: &ResultSchemaDefinition) -> Result<Vec<u8>> {
    if !valid_name(&definition.collection)
        || !valid_name(&definition.natural_key_field)
        || definition.fields.is_empty()
        || definition.fields.len() > MAX_RESULT_FIELDS
    {
        return Err(Error::InvalidInput);
    }
    let mut names = BTreeSet::new();
    for field in &definition.fields {
        if !valid_name(&field.name) || !names.insert(field.name.as_str()) {
            return Err(Error::InvalidInput);
        }
    }
    if !definition.fields.iter().any(|field| {
        field.name == definition.natural_key_field
            && field.required
            && field.field_type == ResultFieldType::String
    }) {
        return Err(Error::InvalidInput);
    }
    let encoded = serde_json::to_vec(definition).map_err(storage)?;
    if encoded.len() > MAX_RESULT_SCHEMA_BYTES {
        return Err(Error::InvalidInput);
    }
    Ok(encoded)
}

fn validate_value(definition: &ResultSchemaDefinition, value: &Value) -> Result<String> {
    let Some(object) = value.as_object() else {
        return Err(Error::InvalidInput);
    };
    if object.len() > definition.fields.len()
        || object
            .keys()
            .any(|key| !definition.fields.iter().any(|field| field.name == *key))
    {
        return Err(Error::InvalidInput);
    }
    for field in &definition.fields {
        let Some(value) = object.get(&field.name) else {
            if field.required {
                return Err(Error::InvalidInput);
            }
            continue;
        };
        let valid = match field.field_type {
            ResultFieldType::String => value.as_str().is_some(),
            ResultFieldType::Integer => value.as_i64().is_some(),
            ResultFieldType::Number => value.is_number(),
            ResultFieldType::Boolean => value.as_bool().is_some(),
        };
        if !valid {
            return Err(Error::InvalidInput);
        }
    }
    let natural_key = object
        .get(&definition.natural_key_field)
        .and_then(Value::as_str)
        .filter(|key| !key.trim().is_empty() && key.len() <= 256)
        .ok_or(Error::InvalidInput)?
        .to_owned();
    Ok(natural_key)
}

fn load_agent_schema_assignment(
    tx: &Transaction<'_>,
    agent_id: Uuid,
) -> Result<AgentResultSchemaAssignment> {
    let agent_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
            [agent_id.to_string()],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if !agent_exists {
        return Err(Error::NotFound);
    }
    let revision: Option<i64> = tx
        .query_row(
            "SELECT revision FROM agent_result_schema_assignments WHERE agent_id=?1",
            [agent_id.to_string()],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?;
    let mut statement = tx
        .prepare(
            "SELECT schema_id FROM agent_result_schema_links WHERE agent_id=?1 ORDER BY schema_id",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([agent_id.to_string()], |row| row.get::<_, String>(0))
        .map_err(storage)?;
    let schema_ids = rows
        .map(|row| uuid(row.map_err(storage)?))
        .collect::<Result<Vec<_>>>()?;
    Ok(AgentResultSchemaAssignment {
        agent_id,
        schema_ids,
        revision: revision.unwrap_or(0),
    })
}

impl OrgStore {
    /// Creates or revises an admin-managed result schema. Once a result uses a
    /// schema, its shape and natural-key meaning are frozen.
    pub fn set_result_schema(
        &mut self,
        actor: &Principal,
        definition: ResultSchemaDefinition,
        expected_revision: i64,
    ) -> Result<ResultSchema> {
        actor.write()?;
        actor.admin()?;
        if !(0..i64::MAX).contains(&expected_revision) {
            return Err(Error::InvalidInput);
        }
        let encoded = validate_definition(&definition)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let schema_count: i64 = tx
            .query_row("SELECT COUNT(*) FROM task_result_schemas", [], |row| {
                row.get(0)
            })
            .map_err(storage)?;
        let existing: Option<(String, i64, bool)> = tx
            .query_row(
                "SELECT s.id,s.revision,EXISTS(SELECT 1 FROM task_result_submissions r WHERE r.schema_id=s.id) FROM task_result_schemas s WHERE s.collection=?1",
                [&definition.collection],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        let (id, revision) = if let Some((id, current, used)) = existing {
            if used || current != expected_revision {
                return Err(Error::Conflict);
            }
            let next = current.checked_add(1).ok_or(Error::InvalidInput)?;
            tx.execute(
                "UPDATE task_result_schemas SET definition_json=?1,revision=?2,updated_at=?3 WHERE id=?4 AND revision=?5",
                params![String::from_utf8(encoded).map_err(storage)?, next, now()?, id, current],
            )
            .map_err(storage)?;
            (uuid(id)?, next)
        } else {
            if expected_revision != 0 {
                return Err(Error::Conflict);
            }
            if schema_count >= MAX_RESULT_SCHEMAS {
                return Err(Error::RateLimited);
            }
            let id = Uuid::new_v4();
            tx.execute(
                "INSERT INTO task_result_schemas(id,collection,definition_json,revision,created_by,updated_at) VALUES (?1,?2,?3,1,?4,?5)",
                params![id.to_string(), definition.collection, String::from_utf8(encoded).map_err(storage)?, actor.user_id.to_string(), now()?],
            )
            .map_err(storage)?;
            (id, 1)
        };
        audit(
            &tx,
            &actor.user_id.to_string(),
            "task_result.schema_updated",
            &id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(ResultSchema {
            id,
            definition,
            revision,
        })
    }

    pub fn result_schemas(&self, actor: &Principal) -> Result<Vec<ResultSchema>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let mut statement = tx
            .prepare("SELECT id,definition_json,revision FROM task_result_schemas ORDER BY collection LIMIT 100")
            .map_err(storage)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(storage)?;
        let mut schemas = Vec::new();
        for row in rows {
            let (id, definition, revision) = row.map_err(storage)?;
            schemas.push(ResultSchema {
                id: uuid(id)?,
                definition: serde_json::from_str(&definition).map_err(storage)?,
                revision,
            });
        }
        Ok(schemas)
    }

    /// Returns one agent's allowed result schemas. Only current admins may inspect assignments.
    pub fn agent_result_schema_assignment(
        &self,
        actor: &Principal,
        agent_id: Uuid,
    ) -> Result<AgentResultSchemaAssignment> {
        actor.read(false)?;
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let assignment = load_agent_schema_assignment(&tx, agent_id)?;
        tx.commit().map_err(storage)?;
        Ok(assignment)
    }

    /// Replaces one agent's allowed result schemas with an audited optimistic revision.
    pub fn set_agent_result_schema_assignment(
        &mut self,
        actor: &Principal,
        agent_id: Uuid,
        schema_ids: &[Uuid],
        expected_revision: i64,
    ) -> Result<AgentResultSchemaAssignment> {
        actor.write()?;
        actor.admin()?;
        if schema_ids.len() > MAX_AGENT_RESULT_SCHEMAS
            || !(0..i64::MAX).contains(&expected_revision)
        {
            return Err(Error::InvalidInput);
        }
        let mut desired = schema_ids.to_vec();
        desired.sort_unstable();
        desired.dedup();
        if desired.len() != schema_ids.len() {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let current = load_agent_schema_assignment(&tx, agent_id)?;
        if current.revision != expected_revision {
            return Err(Error::Conflict);
        }
        if current.schema_ids == desired {
            tx.commit().map_err(storage)?;
            return Ok(current);
        }
        for schema_id in &desired {
            let schema_exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM task_result_schemas WHERE id=?1)",
                    [schema_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if !schema_exists {
                return Err(Error::NotFound);
            }
        }
        let next_revision = current.revision.checked_add(1).ok_or(Error::InvalidInput)?;
        if current.revision == 0 {
            tx.execute(
                "INSERT INTO agent_result_schema_assignments(agent_id,revision,updated_by,updated_at) VALUES(?1,?2,?3,?4)",
                params![agent_id.to_string(), next_revision, actor.user_id.to_string(), now()?],
            )
            .map_err(storage)?;
        } else if tx.execute(
            "UPDATE agent_result_schema_assignments SET revision=?1,updated_by=?2,updated_at=?3 WHERE agent_id=?4 AND revision=?5",
            params![next_revision, actor.user_id.to_string(), now()?, agent_id.to_string(), current.revision],
        ).map_err(storage)? != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "DELETE FROM agent_result_schema_links WHERE agent_id=?1",
            [agent_id.to_string()],
        )
        .map_err(storage)?;
        for schema_id in desired {
            tx.execute(
                "INSERT INTO agent_result_schema_links(agent_id,schema_id) VALUES(?1,?2)",
                params![agent_id.to_string(), schema_id.to_string()],
            )
            .map_err(storage)?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "task_result.agent_schemas_updated",
            &agent_id.to_string(),
        )?;
        let assignment = load_agent_schema_assignment(&tx, agent_id)?;
        tx.commit().map_err(storage)?;
        Ok(assignment)
    }

    /// Records one immutable result per running collaboration task and
    /// atomically upserts the current collection document by natural key.
    pub(super) fn submit_task_result(
        &mut self,
        task_id: Uuid,
        collection: &str,
        value: &Value,
    ) -> Result<TaskToolResult> {
        if !valid_name(collection) {
            return Err(Error::InvalidInput);
        }
        let encoded_value = serde_json::to_vec(value).map_err(storage)?;
        if encoded_value.len() > MAX_RESULT_VALUE_BYTES {
            return Err(Error::InvalidInput);
        }
        let encoded_value = String::from_utf8(encoded_value).map_err(storage)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;

        let provenance: Option<TaskResultProvenance> = tx
            .query_row(
                "SELECT d.authorization_token_id,d.task_id,NULL,NULL,NULL FROM collaboration_dispatch d JOIN tasks t ON t.id=d.task_id JOIN collaboration_message_owners o ON o.task_id=d.task_id WHERE d.task_id=?1 AND t.state='running' UNION ALL SELECT d.authorization_token_id,b.sender_task_id,b.room_id,b.recipient_agent_id,t.profile_id FROM agent_bus_requests b JOIN tasks t ON t.id=b.task_id JOIN collaboration_dispatch d ON d.task_id=b.sender_task_id WHERE b.task_id=?1 AND t.state='running' AND b.state='delivering' AND b.deadline_at>?2 AND t.agent_id=b.recipient_agent_id LIMIT 1",
                params![task_id.to_string(), now()?],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?;
        let Some((token, source_task, bus_room, recipient_agent, task_profile)) = provenance else {
            return Err(Error::Forbidden);
        };
        let actor = collaboration::token_actor(&tx, Uuid::parse_str(&token).map_err(storage)?)?
            .ok_or(Error::Forbidden)?;
        actor.write()?;
        validate_actor(&tx, &actor)?;
        collaboration::authorize_collaboration_task(
            &tx,
            Uuid::parse_str(&source_task).map_err(storage)?,
        )?;
        match (bus_room, recipient_agent, task_profile) {
            (None, None, None) => {}
            (Some(room), Some(agent), Some(task_profile)) => {
                let room_id = uuid(room)?;
                let recipient_id = uuid(agent)?;
                if !collaboration::member_agent(&tx, room_id, recipient_id)? {
                    return Err(Error::Forbidden);
                }
                let Some((recipient_actor, current_profile, _paid)) =
                    collaboration::execution_authority(&tx, recipient_id, &actor)?
                else {
                    return Err(Error::Forbidden);
                };
                if recipient_actor.user_id != actor.user_id
                    || current_profile != uuid(task_profile)?
                {
                    return Err(Error::Forbidden);
                }
            }
            _ => {
                return Err(Error::Forbidden);
            }
        }
        let creator_matches: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND state='running' AND created_by=?2)",
                params![task_id.to_string(), actor.user_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !creator_matches {
            return Err(Error::Forbidden);
        }

        let schema: Option<(String, String)> = tx
            .query_row(
                "SELECT id,definition_json FROM task_result_schemas WHERE collection=?1",
                [collection],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        let Some((schema_id, definition_json)) = schema else {
            return Err(Error::NotFound);
        };
        let agent_id: String = tx
            .query_row(
                "SELECT agent_id FROM tasks WHERE id=?1 AND state='running'",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::Forbidden)?;
        let schema_assigned: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agent_result_schema_links WHERE agent_id=?1 AND schema_id=?2)",
                params![agent_id, schema_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !schema_assigned {
            return Err(Error::Forbidden);
        }
        let definition: ResultSchemaDefinition =
            serde_json::from_str(&definition_json).map_err(storage)?;
        let natural_key = validate_value(&definition, value)?;
        let existing: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT schema_id,value_json,document_revision FROM task_result_submissions WHERE task_id=?1",
                [task_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((existing_schema, existing_value, document_revision)) = existing {
            if existing_schema != schema_id || existing_value != encoded_value {
                return Err(Error::Conflict);
            }
            tx.commit().map_err(storage)?;
            return Ok(TaskToolResult::ResultStored {
                collection: collection.to_owned(),
                natural_key,
                revision: u64::try_from(document_revision).map_err(storage)?,
            });
        }
        let submission_count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM task_result_submissions WHERE schema_id=?1",
                [&schema_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if submission_count >= MAX_RESULT_SUBMISSIONS_PER_SCHEMA {
            return Err(Error::RateLimited);
        }
        let existing_document: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM result_collection_documents WHERE schema_id=?1 AND natural_key=?2)",
                params![schema_id, natural_key],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !existing_document {
            let document_count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM result_collection_documents WHERE schema_id=?1",
                    [&schema_id],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if document_count >= MAX_RESULT_DOCUMENTS {
                return Err(Error::RateLimited);
            }
        }
        let timestamp = now()?;
        let current_revision: Option<i64> = tx
            .query_row(
                "SELECT revision FROM result_collection_documents WHERE schema_id=?1 AND natural_key=?2",
                params![schema_id, natural_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        let next_revision = current_revision
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(Error::InvalidInput)?;
        tx.execute(
            "INSERT INTO task_result_submissions(task_id,schema_id,natural_key,value_json,document_revision,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![task_id.to_string(), schema_id, natural_key, encoded_value, next_revision, timestamp],
        )
        .map_err(storage)?;
        tx.execute(
            "INSERT INTO result_collection_documents(schema_id,natural_key,task_id,value_json,revision,updated_at) VALUES (?1,?2,?3,?4,1,?5) ON CONFLICT(schema_id,natural_key) DO UPDATE SET task_id=excluded.task_id,value_json=excluded.value_json,revision=result_collection_documents.revision+1,updated_at=excluded.updated_at",
            params![schema_id, natural_key, task_id.to_string(), encoded_value, timestamp],
        )
        .map_err(storage)?;
        let revision: i64 = tx
            .query_row(
                "SELECT revision FROM result_collection_documents WHERE schema_id=?1 AND natural_key=?2",
                params![schema_id, natural_key],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if revision != next_revision {
            return Err(Error::Conflict);
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "task_result.upserted",
            &task_id.to_string(),
        )?;
        event(&tx, task_id, "result_recorded", "")?;
        tx.commit().map_err(storage)?;
        Ok(TaskToolResult::ResultStored {
            collection: collection.to_owned(),
            natural_key,
            revision: u64::try_from(revision).map_err(storage)?,
        })
    }

    /// Reads a bounded page of documents. Only current administrators may
    /// inspect this potentially sensitive structured data.
    pub fn result_documents(
        &self,
        actor: &Principal,
        collection: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ResultDocument>> {
        actor.read(false)?;
        actor.admin()?;
        if !valid_name(collection)
            || !(1..=MAX_COLLECTION_PAGE).contains(&limit)
            || after.is_some_and(|key| key.is_empty() || key.len() > 256)
        {
            return Err(Error::InvalidInput);
        }
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let schema_id: Option<String> = tx
            .query_row(
                "SELECT id FROM task_result_schemas WHERE collection=?1",
                [collection],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        let schema_id = schema_id.ok_or(Error::NotFound)?;
        let mut statement = tx
            .prepare(
                "SELECT natural_key,task_id,value_json,revision,updated_at FROM result_collection_documents WHERE schema_id=?1 AND (?2 IS NULL OR natural_key>?2) ORDER BY natural_key LIMIT ?3",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(
                params![schema_id, after, i64::try_from(limit).map_err(storage)?],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .map_err(storage)?;
        let mut documents = Vec::new();
        for row in rows {
            let (natural_key, task_id, value, revision, updated_at) = row.map_err(storage)?;
            documents.push(ResultDocument {
                collection: collection.to_owned(),
                natural_key,
                task_id: uuid(task_id)?,
                value: serde_json::from_str(&value).map_err(storage)?,
                revision: u64::try_from(revision).map_err(storage)?,
                updated_at,
            });
        }
        Ok(documents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, Role, Scope, Secret, TaskToolCall};
    use tempfile::tempdir;

    fn dispatch_result_task(org: &mut OrgStore, actor: &Principal, room: Uuid, key: &str) -> Uuid {
        let message = org
            .post_human_message(actor, room, key, "produce a structured result", None)
            .unwrap();
        assert_eq!(org.dispatch_collaboration(None).unwrap(), 1, "key={key}");
        let task: String = org
            .conn
            .query_row(
                "SELECT task_id FROM collaboration_dispatch WHERE message_id=?1",
                [message.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        Uuid::parse_str(&task).unwrap()
    }

    #[test]
    fn task_result_submission_requires_an_explicit_agent_schema_assignment() {
        let directory = tempdir().unwrap();
        let store = super::super::Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "assignment test",
                "owner",
                &Secret::new("assignment test password".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let profile = org
            .create_profile(&actor, "assignment-worker", DriverKind::Mock, false)
            .unwrap();
        let worker = org
            .create_agent(&actor, "assignment-worker", profile.id)
            .unwrap();
        let other_profile = org
            .create_profile(&actor, "other-assignment-worker", DriverKind::Mock, false)
            .unwrap();
        let other_worker = org
            .create_agent(&actor, "other-assignment-worker", other_profile.id)
            .unwrap();
        let room = org
            .create_group_room(&actor, "assigned results", &[worker.id, other_worker.id])
            .unwrap();
        let mut policy = org.proactive_collaboration_policy(&actor).unwrap();
        policy.enabled = true;
        policy.interval_seconds = 3600;
        policy.cooldown_seconds = 3600;
        policy.max_turns = 4;
        policy.max_tasks_per_hour = 16;
        org.set_proactive_collaboration_policy(&actor, &policy)
            .unwrap();
        org.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=?1",
                [now().unwrap()],
            )
            .unwrap();
        let schema = org
            .set_result_schema(
                &actor,
                ResultSchemaDefinition {
                    collection: "assigned_results".into(),
                    natural_key_field: "id".into(),
                    fields: vec![botbook_core::ResultFieldDefinition {
                        name: "id".into(),
                        field_type: ResultFieldType::String,
                        required: true,
                    }],
                },
                0,
            )
            .unwrap();
        let task_id = dispatch_result_task(&mut org, &actor, room.id, "unassigned-result");
        assert_eq!(org.claim().unwrap().unwrap().id, task_id);
        let task_agent: String = org
            .conn
            .query_row(
                "SELECT agent_id FROM tasks WHERE id=?1",
                [task_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let task_agent = Uuid::parse_str(&task_agent).unwrap();
        let other_agent = if task_agent == worker.id {
            other_worker.id
        } else {
            worker.id
        };
        let call = TaskToolCall::SubmitResult {
            collection: "assigned_results".into(),
            value: serde_json::json!({"id":"entry-1"}),
        };
        assert!(matches!(
            org.execute_task_tool(task_id, call.clone()),
            Err(Error::Forbidden)
        ));

        org.set_agent_result_schema_assignment(&actor, other_agent, &[schema.id], 0)
            .unwrap();
        assert!(matches!(
            org.execute_task_tool(task_id, call.clone()),
            Err(Error::Forbidden)
        ));
        let assignment = org
            .set_agent_result_schema_assignment(&actor, task_agent, &[schema.id], 0)
            .unwrap();
        assert_eq!(assignment.revision, 1);
        org.verify_audit().unwrap();
        assert_eq!(
            org.execute_task_tool(task_id, call).unwrap(),
            TaskToolResult::ResultStored {
                collection: "assigned_results".into(),
                natural_key: "entry-1".into(),
                revision: 1,
            }
        );
    }

    #[test]
    fn task_results_validate_upsert_by_natural_key_and_freeze_schema() {
        let directory = tempdir().unwrap();
        let store = super::super::Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "result test",
                "owner",
                &botbook_core::Secret::new("result test password".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let lead = org.agents(&actor).unwrap()[0].id;
        let profile = org
            .create_profile(&actor, "result-worker", DriverKind::Mock, false)
            .unwrap();
        let worker = org
            .create_agent(&actor, "result-worker", profile.id)
            .unwrap();
        let profile_two = org
            .create_profile(&actor, "result-worker-2", DriverKind::Mock, false)
            .unwrap();
        let worker_two = org
            .create_agent(&actor, "result-worker-2", profile_two.id)
            .unwrap();
        let room = org
            .create_group_room(&actor, "results", &[lead, worker.id, worker_two.id])
            .unwrap();
        let mut policy = org.proactive_collaboration_policy(&actor).unwrap();
        policy.enabled = true;
        policy.interval_seconds = 3600;
        policy.cooldown_seconds = 3600;
        policy.max_turns = 4;
        policy.max_tasks_per_hour = 16;
        org.set_proactive_collaboration_policy(&actor, &policy)
            .unwrap();
        org.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=?1",
                [now().unwrap()],
            )
            .unwrap();

        let definition = ResultSchemaDefinition {
            collection: "inventory".into(),
            natural_key_field: "sku".into(),
            fields: vec![
                botbook_core::ResultFieldDefinition {
                    name: "sku".into(),
                    field_type: ResultFieldType::String,
                    required: true,
                },
                botbook_core::ResultFieldDefinition {
                    name: "quantity".into(),
                    field_type: ResultFieldType::Integer,
                    required: true,
                },
                botbook_core::ResultFieldDefinition {
                    name: "active".into(),
                    field_type: ResultFieldType::Boolean,
                    required: false,
                },
            ],
        };
        let schema = org
            .set_result_schema(&actor, definition.clone(), 0)
            .unwrap();
        assert_eq!(schema.revision, 1);
        for agent_id in [lead, worker.id, worker_two.id] {
            assert_eq!(
                org.set_agent_result_schema_assignment(&actor, agent_id, &[schema.id], 0)
                    .unwrap()
                    .schema_ids,
                vec![schema.id]
            );
        }
        assert!(matches!(
            org.set_result_schema(&actor, definition.clone(), 0),
            Err(Error::Conflict)
        ));

        let first = dispatch_result_task(&mut org, &actor, room.id, "result-root-1");
        assert_eq!(org.claim().unwrap().unwrap().id, first);
        let first_value = serde_json::json!({"sku":"SKU-1","quantity":5,"active":true});
        org.conn
            .execute_batch(
                "CREATE TRIGGER test_reject_result_audit BEFORE INSERT ON audit WHEN NEW.action='task_result.upserted' BEGIN SELECT RAISE(ABORT,'test rejection'); END",
            )
            .unwrap();
        assert!(matches!(
            org.execute_task_tool(
                first,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: first_value.clone(),
                },
            ),
            Err(Error::Storage)
        ));
        assert!(
            org.result_documents(&actor, "inventory", None, 10)
                .unwrap()
                .is_empty()
        );
        org.conn
            .execute_batch("DROP TRIGGER test_reject_result_audit")
            .unwrap();
        let result = org
            .execute_task_tool(
                first,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: first_value.clone(),
                },
            )
            .unwrap();
        assert_eq!(
            result,
            TaskToolResult::ResultStored {
                collection: "inventory".into(),
                natural_key: "SKU-1".into(),
                revision: 1,
            }
        );
        assert!(matches!(
            org.execute_task_tool(
                first,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: serde_json::json!({"sku":"SKU-1","quantity":"5"}),
                },
            ),
            Err(Error::InvalidInput)
        ));
        assert_eq!(
            org.execute_task_tool(
                first,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: first_value.clone(),
                },
            )
            .unwrap(),
            result
        );
        assert!(matches!(
            org.execute_task_tool(
                first,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: serde_json::json!({"sku":"SKU-1","quantity":6}),
                },
            ),
            Err(Error::Conflict)
        ));
        org.complete(first, "structured result recorded").unwrap();

        let second = dispatch_result_task(&mut org, &actor, room.id, "result-root-2");
        assert_eq!(org.claim().unwrap().unwrap().id, second);
        let second_value = serde_json::json!({"sku":"SKU-1","quantity":7});
        let result = org
            .execute_task_tool(
                second,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: second_value.clone(),
                },
            )
            .unwrap();
        assert_eq!(
            result,
            TaskToolResult::ResultStored {
                collection: "inventory".into(),
                natural_key: "SKU-1".into(),
                revision: 2,
            }
        );
        org.complete(second, "structured result recorded").unwrap();

        let third = dispatch_result_task(&mut org, &actor, room.id, "result-root-3");
        assert_eq!(org.claim().unwrap().unwrap().id, third);
        let third_value = serde_json::json!({"sku":"SKU-2","quantity":9});
        assert_eq!(
            org.execute_task_tool(
                third,
                TaskToolCall::SubmitResult {
                    collection: "inventory".into(),
                    value: third_value.clone(),
                },
            )
            .unwrap(),
            TaskToolResult::ResultStored {
                collection: "inventory".into(),
                natural_key: "SKU-2".into(),
                revision: 1,
            }
        );
        org.complete(third, "structured result recorded").unwrap();
        assert!(matches!(
            org.set_result_schema(&actor, definition, 1),
            Err(Error::Conflict)
        ));

        let documents = org.result_documents(&actor, "inventory", None, 10).unwrap();
        assert_eq!(documents.len(), 2);
        assert_eq!(documents[0].task_id, second);
        assert_eq!(documents[0].revision, 2);
        assert_eq!(documents[0].value, second_value);
        assert_eq!(documents[1].task_id, third);
        assert_eq!(documents[1].revision, 1);
        assert_eq!(documents[1].value, third_value);
        let page_one = org.result_documents(&actor, "inventory", None, 1).unwrap();
        assert_eq!(page_one.len(), 1);
        assert_eq!(page_one[0].natural_key, "SKU-1");
        let page_two = org
            .result_documents(&actor, "inventory", Some(&page_one[0].natural_key), 1)
            .unwrap();
        assert_eq!(page_two.len(), 1);
        assert_eq!(page_two[0].natural_key, "SKU-2");
        assert!(org.verify_audit().unwrap() >= 1);
        drop(org);
        let mut reopened = store.open(org_id).unwrap();
        let actor = reopened.authenticate(&token).unwrap();
        assert_eq!(
            reopened
                .result_documents(&actor, "inventory", None, 10)
                .unwrap(),
            documents
        );
        let reader = reopened
            .create_user(
                &actor,
                "result-reader",
                &Secret::new("reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = reopened.authenticate(&reader).unwrap();
        assert!(matches!(
            reopened.result_documents(&reader, "inventory", None, 10),
            Err(Error::Forbidden)
        ));
    }

    #[test]
    fn bus_task_cannot_write_result_after_recipient_grant_is_revoked() {
        let directory = tempdir().unwrap();
        let store = super::super::Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "revocation test",
                "owner",
                &botbook_core::Secret::new("revocation test password".into()),
            )
            .unwrap();
        let mut org = store.open(org_id).unwrap();
        let actor = org.authenticate(&token).unwrap();
        let first_profile = org
            .create_profile(&actor, "paid-one", DriverKind::ClaudeCli, true)
            .unwrap();
        let first = org
            .create_agent(&actor, "paid-one", first_profile.id)
            .unwrap();
        let second_profile = org
            .create_profile(&actor, "paid-two", DriverKind::ClaudeCli, true)
            .unwrap();
        let second = org
            .create_agent(&actor, "paid-two", second_profile.id)
            .unwrap();
        org.set_agent_collaboration_consent(&actor, first.id, true)
            .unwrap();
        org.set_agent_collaboration_consent(&actor, second.id, true)
            .unwrap();
        let room = org
            .create_group_room(&actor, "revocation", &[first.id, second.id])
            .unwrap();
        let mut policy = org.proactive_collaboration_policy(&actor).unwrap();
        policy.enabled = true;
        policy.interval_seconds = 3600;
        policy.cooldown_seconds = 3600;
        policy.max_turns = 4;
        policy.max_tasks_per_hour = 16;
        policy.allow_unknown_subscription_quota = true;
        org.set_proactive_collaboration_policy(&actor, &policy)
            .unwrap();
        org.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=?1",
                [now().unwrap()],
            )
            .unwrap();
        let schema = org
            .set_result_schema(
                &actor,
                ResultSchemaDefinition {
                    collection: "revocations".into(),
                    natural_key_field: "id".into(),
                    fields: vec![botbook_core::ResultFieldDefinition {
                        name: "id".into(),
                        field_type: ResultFieldType::String,
                        required: true,
                    }],
                },
                0,
            )
            .unwrap();
        org.set_agent_result_schema_assignment(&actor, first.id, &[schema.id], 0)
            .unwrap();
        org.set_agent_result_schema_assignment(&actor, second.id, &[schema.id], 0)
            .unwrap();

        org.post_human_message(&actor, room.id, "revocation-root", "delegate", None)
            .unwrap();
        assert_eq!(org.dispatch_collaboration(None).unwrap(), 1);
        let sender = org.claim().unwrap().unwrap();
        let sender_agent = sender.agent_id;
        let recipient_agent = if sender_agent == first.id {
            second.id
        } else {
            assert_eq!(sender_agent, second.id);
            first.id
        };
        org.set_lead_delegation_permissions(
            &actor,
            &botbook_core::collaboration::LeadDelegationPermissions {
                lead_agent_id: sender_agent,
                allow_create: false,
                allow_remove: false,
                allow_call: true,
                max_children: 0,
                revision: 0,
            },
        )
        .unwrap();
        assert_eq!(
            org.execute_task_tool(
                sender.id,
                botbook_core::TaskToolCall::SendRequest {
                    recipient_agent_id: recipient_agent,
                    idempotency_key: "revoke-eligibility".into(),
                    request: serde_json::json!({"job":"write result"}),
                    ttl_seconds: 120,
                },
            )
            .unwrap(),
            TaskToolResult::RequestQueued {
                recipient_task_id: org
                    .agent_bus_request(&actor, sender.id, "revoke-eligibility")
                    .unwrap()
                    .task_id,
            }
        );
        org.complete(sender.id, "request queued").unwrap();
        let recipient = org.claim().unwrap().unwrap();
        assert_eq!(recipient.agent_id, recipient_agent);
        org.set_agent_collaboration_consent(&actor, recipient_agent, false)
            .unwrap();

        assert!(matches!(
            org.execute_task_tool(
                recipient.id,
                botbook_core::TaskToolCall::SubmitResult {
                    collection: "revocations".into(),
                    value: serde_json::json!({"id":"task-1"}),
                },
            ),
            Err(Error::Forbidden)
        ));
        assert!(
            org.result_documents(&actor, "revocations", None, 10)
                .unwrap()
                .is_empty()
        );
    }
}
