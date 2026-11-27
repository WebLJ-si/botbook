use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    AgentSkill, Error, Principal, Result, SkillTrustBoundary, TaskSkillSnapshot, Uuid,
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

fn valid_key(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= botbook_core::skills::MAX_SKILL_KEY_BYTES
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-' || *byte == b'_'
        })
}

#[derive(Debug, Clone, Copy)]
pub struct AgentSkillInput<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub description: &'a str,
    pub body: &'a str,
    pub expected_revision: i64,
}

impl<'a> AgentSkillInput<'a> {
    pub fn new(
        key: &'a str,
        name: &'a str,
        description: &'a str,
        body: &'a str,
        expected_revision: i64,
    ) -> Self {
        Self {
            key,
            name,
            description,
            body,
            expected_revision,
        }
    }
}

fn valid_single_line(value: &str, max_bytes: usize, allow_empty: bool) -> bool {
    (allow_empty || !value.trim().is_empty())
        && value.len() <= max_bytes
        && !value.chars().any(char::is_control)
}

fn valid_body(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= botbook_core::skills::MAX_SKILL_BODY_BYTES
        && !value
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
}

fn load_skill_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<(String, String, String, String, i64)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
    ))
}

fn into_agent_skill(agent_id: Uuid, row: (String, String, String, String, i64)) -> AgentSkill {
    AgentSkill {
        agent_id,
        key: row.0,
        name: row.1,
        description: row.2,
        body: row.3,
        revision: row.4,
        trust_boundary: SkillTrustBoundary::UntrustedContext,
    }
}

fn ensure_agent_exists(tx: &Transaction<'_>, agent_id: Uuid) -> Result<()> {
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1)",
            [agent_id.to_string()],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if exists { Ok(()) } else { Err(Error::NotFound) }
}

pub(super) fn snapshot_for_task(
    tx: &Transaction<'_>,
    task_id: Uuid,
    agent_id: Uuid,
    timestamp: i64,
) -> Result<()> {
    tx.execute(
        "INSERT INTO task_skill_snapshots(task_id,agent_id,skill_key,name,description,body,revision,snapshot_at) SELECT ?1,agent_id,skill_key,name,description,body,revision,?3 FROM agent_skills WHERE agent_id=?2 ORDER BY skill_key",
        params![task_id.to_string(), agent_id.to_string(), timestamp],
    )
    .map_err(storage)?;
    Ok(())
}

impl OrgStore {
    /// Create or revise one bounded skill. Content is stored and returned only
    /// as untrusted context; it is never parsed as a server command.
    pub fn set_agent_skill(
        &mut self,
        actor: &Principal,
        agent_id: Uuid,
        input: AgentSkillInput<'_>,
    ) -> Result<AgentSkill> {
        let AgentSkillInput {
            key,
            name,
            description,
            body,
            expected_revision,
        } = input;
        actor.write()?;
        actor.admin()?;
        if !valid_key(key)
            || !valid_single_line(name, botbook_core::skills::MAX_SKILL_NAME_BYTES, false)
            || !valid_single_line(
                description,
                botbook_core::skills::MAX_SKILL_DESCRIPTION_BYTES,
                true,
            )
            || !valid_body(body)
            || !(0..i64::MAX).contains(&expected_revision)
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        ensure_agent_exists(&tx, agent_id)?;
        let current: Option<i64> = tx
            .query_row(
                "SELECT revision FROM agent_skills WHERE agent_id=?1 AND skill_key=?2",
                params![agent_id.to_string(), key],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        let revision = match current {
            Some(current) if current == expected_revision => {
                let next = current.checked_add(1).ok_or(Error::InvalidInput)?;
                if tx.execute(
                    "UPDATE agent_skills SET name=?1,description=?2,body=?3,revision=?4,updated_by=?5,updated_at=?6 WHERE agent_id=?7 AND skill_key=?8 AND revision=?9",
                    params![name, description, body, next, actor.user_id.to_string(), now()?, agent_id.to_string(), key, current],
                ).map_err(storage)? != 1 {
                    return Err(Error::Conflict);
                }
                next
            }
            Some(_) => return Err(Error::Conflict),
            None if expected_revision == 0 => {
                let count: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM agent_skills WHERE agent_id=?1",
                        [agent_id.to_string()],
                        |row| row.get(0),
                    )
                    .map_err(storage)?;
                if usize::try_from(count).map_err(storage)?
                    >= botbook_core::skills::MAX_AGENT_SKILLS
                {
                    return Err(Error::RateLimited);
                }
                tx.execute(
                    "INSERT INTO agent_skills(agent_id,skill_key,name,description,body,revision,updated_by,updated_at) VALUES(?1,?2,?3,?4,?5,1,?6,?7)",
                    params![agent_id.to_string(), key, name, description, body, actor.user_id.to_string(), now()?],
                )
                .map_err(storage)?;
                1
            }
            None => return Err(Error::Conflict),
        };
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent_skill.updated",
            &format!("{}:{key}:{revision}", agent_id),
        )?;
        tx.commit().map_err(storage)?;
        Ok(AgentSkill {
            agent_id,
            key: key.to_owned(),
            name: name.to_owned(),
            description: description.to_owned(),
            body: body.to_owned(),
            revision,
            trust_boundary: SkillTrustBoundary::UntrustedContext,
        })
    }

    /// Remove a skill from future task snapshots. Existing task snapshots remain immutable.
    pub fn delete_agent_skill(
        &mut self,
        actor: &Principal,
        agent_id: Uuid,
        key: &str,
        expected_revision: i64,
    ) -> Result<()> {
        actor.write()?;
        actor.admin()?;
        if !valid_key(key) || !(1..i64::MAX).contains(&expected_revision) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        ensure_agent_exists(&tx, agent_id)?;
        let changed = tx
            .execute(
                "DELETE FROM agent_skills WHERE agent_id=?1 AND skill_key=?2 AND revision=?3",
                params![agent_id.to_string(), key, expected_revision],
            )
            .map_err(storage)?;
        if changed != 1 {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_skills WHERE agent_id=?1 AND skill_key=?2)",
                    params![agent_id.to_string(), key],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            return Err(if exists {
                Error::Conflict
            } else {
                Error::NotFound
            });
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "agent_skill.deleted",
            &format!("{}:{key}:{expected_revision}", agent_id),
        )?;
        tx.commit().map_err(storage)?;
        Ok(())
    }

    /// Return the live library to administrators. Non-admin agents/users must use
    /// a task-bound snapshot so revisions cannot change underneath a task.
    pub fn agent_skills(&self, actor: &Principal, agent_id: Uuid) -> Result<Vec<AgentSkill>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        ensure_agent_exists(&tx, agent_id)?;
        let mut statement = tx
            .prepare("SELECT skill_key,name,description,body,revision FROM agent_skills WHERE agent_id=?1 ORDER BY skill_key LIMIT ?2")
            .map_err(storage)?;
        let rows = statement
            .query_map(
                params![
                    agent_id.to_string(),
                    (botbook_core::skills::MAX_AGENT_SKILLS + 1) as i64
                ],
                load_skill_row,
            )
            .map_err(storage)?;
        let skills = rows
            .map(|row| {
                row.map_err(storage)
                    .map(|row| into_agent_skill(agent_id, row))
            })
            .collect::<Result<Vec<_>>>()?;
        if skills.len() > botbook_core::skills::MAX_AGENT_SKILLS {
            return Err(Error::RateLimited);
        }
        Ok(skills)
    }

    /// Return the immutable skill versions captured when an authorized task was enqueued.
    pub fn task_skill_snapshots(
        &self,
        actor: &Principal,
        task_id: Uuid,
    ) -> Result<Vec<TaskSkillSnapshot>> {
        let auth_tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&auth_tx, actor)?;
        auth_tx.commit().map_err(storage)?;
        let task = self.task(actor, task_id)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        if actor.role.can_admin() {
            actor.admin()?;
        } else {
            let creator: String = tx
                .query_row(
                    "SELECT created_by FROM tasks WHERE id=?1",
                    [task_id.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if uuid(creator)? != actor.user_id {
                return Err(Error::Forbidden);
            }
        }
        let mut statement = tx.prepare(
            "SELECT skill_key,name,description,body,revision FROM task_skill_snapshots WHERE task_id=?1 AND agent_id=?2 ORDER BY skill_key LIMIT ?3",
        ).map_err(storage)?;
        let rows = statement
            .query_map(
                params![
                    task_id.to_string(),
                    task.agent_id.to_string(),
                    (botbook_core::skills::MAX_AGENT_SKILLS + 1) as i64
                ],
                load_skill_row,
            )
            .map_err(storage)?;
        let snapshots = rows
            .map(|row| {
                let skill = into_agent_skill(task.agent_id, row.map_err(storage)?);
                Ok(TaskSkillSnapshot {
                    task_id,
                    agent_id: task.agent_id,
                    key: skill.key,
                    name: skill.name,
                    description: skill.description,
                    body: skill.body,
                    revision: skill.revision,
                    trust_boundary: SkillTrustBoundary::UntrustedContext,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if snapshots.len() > botbook_core::skills::MAX_AGENT_SKILLS {
            return Err(Error::RateLimited);
        }
        drop(statement);
        tx.commit().map_err(storage)?;
        Ok(snapshots)
    }

    /// Load immutable task snapshots for the trusted worker's provider-context builder.
    pub(super) fn task_skill_prompt_snapshots(
        &self,
        task_id: Uuid,
    ) -> Result<Vec<TaskSkillSnapshot>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT s.agent_id,s.skill_key,s.name,s.description,s.body,s.revision FROM task_skill_snapshots s JOIN tasks t ON t.id=s.task_id AND t.agent_id=s.agent_id WHERE s.task_id=?1 ORDER BY s.skill_key LIMIT ?2",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(
                params![
                    task_id.to_string(),
                    (botbook_core::skills::MAX_AGENT_SKILLS + 1) as i64
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                    ))
                },
            )
            .map_err(storage)?;
        let snapshots = rows
            .map(|row| {
                let (agent_id, key, name, description, body, revision) = row.map_err(storage)?;
                Ok(TaskSkillSnapshot {
                    task_id,
                    agent_id: uuid(agent_id)?,
                    key,
                    name,
                    description,
                    body,
                    revision,
                    trust_boundary: SkillTrustBoundary::UntrustedContext,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        drop(statement);
        if snapshots.len() > botbook_core::skills::MAX_AGENT_SKILLS
            || !botbook_core::skills::untrusted_skill_context_fits_prompt(&snapshots)
        {
            return Err(Error::RateLimited);
        }
        Ok(snapshots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use botbook_core::{DriverKind, EnqueueRequest, Execution, Role, Scope, Secret};

    fn setup() -> (tempfile::TempDir, Store, Uuid, Secret, Uuid) {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org_id, token) = store
            .bootstrap(
                "Skill organization",
                "owner",
                &Secret::new("skill test owner password".into()),
            )
            .unwrap();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let profile = db
            .create_profile(&owner, "skill-agent-profile", DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&owner, "skill-agent", profile.id).unwrap();
        (directory, store, org_id, token, agent.id)
    }

    fn input<'a>(
        key: &'a str,
        name: &'a str,
        description: &'a str,
        body: &'a str,
        expected_revision: i64,
    ) -> AgentSkillInput<'a> {
        AgentSkillInput::new(key, name, description, body, expected_revision)
    }

    #[test]
    fn agent_skills_are_admin_scoped_versioned_bounded_and_audited() {
        let (_directory, store, org_id, token, agent_id) = setup();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "skill-member",
                &Secret::new("skill member password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let member = db.authenticate(&member_token).unwrap();
        assert!(matches!(
            db.set_agent_skill(
                &member,
                agent_id,
                input("summary", "Summary", "", "Be concise.", 0)
            ),
            Err(Error::Forbidden)
        ));

        let audit_before_create: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM audit", [], |row| row.get(0))
            .unwrap();
        let skill = db
            .set_agent_skill(
                &owner,
                agent_id,
                input("summary", "Summary", "", "Be concise.", 0),
            )
            .unwrap();
        assert_eq!(skill.revision, 1);
        assert_eq!(skill.trust_boundary, SkillTrustBoundary::UntrustedContext);
        let audit_before_replay: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM audit", [], |row| row.get(0))
            .unwrap();
        assert_eq!(audit_before_replay, audit_before_create + 1);
        let audited_target: String = db
            .conn
            .query_row(
                "SELECT target FROM audit WHERE action='agent_skill.updated' ORDER BY seq DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!audited_target.contains("Be concise."));
        assert!(matches!(
            db.set_agent_skill(
                &owner,
                agent_id,
                input("summary", "Summary", "", "Be concise.", 0)
            ),
            Err(Error::Conflict)
        ));
        let audit_after_replay: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM audit", [], |row| row.get(0))
            .unwrap();
        assert_eq!(audit_before_replay, audit_after_replay);
        assert_eq!(
            db.agent_skills(&owner, agent_id).unwrap(),
            vec![skill.clone()]
        );

        let too_long_name = "x".repeat(botbook_core::skills::MAX_SKILL_NAME_BYTES + 1);
        let too_long_description =
            "x".repeat(botbook_core::skills::MAX_SKILL_DESCRIPTION_BYTES + 1);
        let too_long_body = "x".repeat(botbook_core::skills::MAX_SKILL_BODY_BYTES + 1);
        for (key, name, description, body) in [
            ("Bad Key", "Name", "", "body"),
            ("bad", &too_long_name, "", "body"),
            ("bad", "Name", too_long_description.as_str(), "body"),
            ("bad", "Name", "", &too_long_body),
            ("bad", "Name", "", "bad\u{0000}control"),
        ] {
            assert!(matches!(
                db.set_agent_skill(&owner, agent_id, input(key, name, description, body, 0)),
                Err(Error::InvalidInput)
            ));
        }
        assert_eq!(db.agent_skills(&owner, agent_id).unwrap().len(), 1);
        for index in 0..botbook_core::skills::MAX_AGENT_SKILLS - 1 {
            db.set_agent_skill(
                &owner,
                agent_id,
                input(
                    &format!("skill-{index:02}"),
                    "Bounded skill",
                    "",
                    "Untrusted text.",
                    0,
                ),
            )
            .unwrap();
        }
        assert!(matches!(
            db.set_agent_skill(
                &owner,
                agent_id,
                input("overflow", "Overflow", "", "body", 0)
            ),
            Err(Error::RateLimited)
        ));
        assert_eq!(
            db.agent_skills(&owner, agent_id).unwrap().len(),
            botbook_core::skills::MAX_AGENT_SKILLS
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn task_skill_snapshots_are_creator_scoped_immutable_and_replay_safe() {
        let (_directory, store, org_id, token, agent_id) = setup();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let first = db
            .set_agent_skill(
                &owner,
                agent_id,
                input("summary", "Summary", "metadata", "original body", 0),
            )
            .unwrap();
        let task = db
            .enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "Task prompt",
                    shared: false,
                    approval: false,
                    key: "snapshot-key",
                    execution: &Execution::Mock,
                    agent_id: Some(agent_id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        let snapshot = db.task_skill_snapshots(&owner, task.id).unwrap();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].revision, 1);
        assert_eq!(snapshot[0].body, "original body");
        assert_eq!(
            snapshot[0].trust_boundary,
            SkillTrustBoundary::UntrustedContext
        );

        db.set_agent_skill(
            &owner,
            agent_id,
            input("summary", "New summary", "new metadata", "changed body", 1),
        )
        .unwrap();
        assert_eq!(db.task_skill_snapshots(&owner, task.id).unwrap(), snapshot);
        assert_eq!(db.agent_skills(&owner, agent_id).unwrap()[0].revision, 2);
        assert_eq!(
            db.enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "Task prompt",
                    shared: false,
                    approval: false,
                    key: "snapshot-key",
                    execution: &Execution::Mock,
                    agent_id: Some(agent_id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap()
            .id,
            task.id
        );
        assert_eq!(db.task_skill_snapshots(&owner, task.id).unwrap(), snapshot);
        assert!(matches!(
            db.delete_agent_skill(&owner, agent_id, "summary", 1),
            Err(Error::Conflict)
        ));
        assert_eq!(db.agent_skills(&owner, agent_id).unwrap()[0].revision, 2);
        db.delete_agent_skill(&owner, agent_id, "summary", 2)
            .unwrap();
        assert!(db.agent_skills(&owner, agent_id).unwrap().is_empty());
        assert_eq!(db.task_skill_snapshots(&owner, task.id).unwrap(), snapshot);
        assert_eq!(first.revision, 1);

        drop(db);
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let prompt_context = db.organization_context_for_task(task.id).unwrap();
        assert_eq!(prompt_context.untrusted_agent_skills, snapshot);
        assert_eq!(
            prompt_context.untrusted_agent_skills[0].body,
            "original body"
        );

        let reader_token = db
            .create_user(
                &owner,
                "skill-reader",
                &Secret::new("skill reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let reader = db.authenticate(&reader_token).unwrap();
        assert!(matches!(
            db.task_skill_snapshots(&reader, task.id),
            Err(Error::Forbidden)
        ));

        let other_dir = tempfile::tempdir().unwrap();
        let other_store = Store::new(other_dir.path()).unwrap();
        let (other_org, other_token) = other_store
            .bootstrap(
                "Other organization",
                "other-owner",
                &Secret::new("other owner password".into()),
            )
            .unwrap();
        let mut other_db = other_store.open(other_org).unwrap();
        let other_owner = other_db.authenticate(&other_token).unwrap();
        assert!(matches!(
            other_db.agent_skills(&other_owner, agent_id),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            other_db.set_agent_skill(
                &other_owner,
                agent_id,
                input("foreign", "Foreign", "", "body", 0),
            ),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            other_db.task_skill_snapshots(&other_owner, task.id),
            Err(Error::NotFound)
        ));
        db.verify_audit().unwrap();
    }

    #[test]
    fn task_skill_prompt_rejects_oversize_snapshot_set() {
        let (_directory, store, org_id, token, agent_id) = setup();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        for key in ["first", "second"] {
            db.set_agent_skill(
                &owner,
                agent_id,
                input(
                    key,
                    "Bounded skill",
                    "",
                    &"x".repeat(botbook_core::skills::MAX_SKILL_BODY_BYTES),
                    0,
                ),
            )
            .unwrap();
        }
        let task = db
            .enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "Task prompt",
                    shared: false,
                    approval: false,
                    key: "oversize-skill-context",
                    execution: &Execution::Mock,
                    agent_id: Some(agent_id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap();
        assert!(matches!(
            db.organization_context_for_task(task.id),
            Err(Error::RateLimited)
        ));
    }
}
