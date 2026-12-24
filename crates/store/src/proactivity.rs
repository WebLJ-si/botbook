//! One managed schedule per proactive agent. Dispatch and authority stay in `schedules`.
use super::{OrgStore, audit, collaboration, now, schedules, storage, uuid, validate_actor};
use botbook_core::{
    AgentProactivity, Error, Principal, ProactivityLevel, Result, SetAgentProactivity, Uuid,
    collaboration::ProactiveBrief,
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

const MIN_INTERVAL_SECONDS: u32 = 600;
const MAX_INTERVAL_SECONDS: u32 = 86_400;
const MAX_INSTRUCTIONS_BYTES: usize = 8_192;
const FIRST_RUN_DELAY_SECONDS: i64 = 60;

fn level_key(level: ProactivityLevel) -> Option<&'static str> {
    match level {
        ProactivityLevel::Off => None,
        ProactivityLevel::Low => Some("low"),
        ProactivityLevel::Medium => Some("medium"),
        ProactivityLevel::High => Some("high"),
    }
}

fn validate_enable(request: &SetAgentProactivity) -> Result<()> {
    if !request.consent
        || !(MIN_INTERVAL_SECONDS..=MAX_INTERVAL_SECONDS).contains(&request.interval_seconds)
        || request.instructions.trim().is_empty()
        || request.instructions.len() > MAX_INSTRUCTIONS_BYTES
        || request
            .instructions
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

type ProactiveRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    u32,
    bool,
    i64,
);

/// The stored setting. `enabled` is false as soon as the row could no longer run.
fn view(tx: &Transaction<'_>, agent: Uuid) -> Result<Option<AgentProactivity>> {
    let row: Option<ProactiveRow> = tx
        .query_row(
            "SELECT proactive_level,prompt,room_id,profile_id,created_by,authorization_token_id,interval_seconds,enabled,next_run_at FROM scheduled_agent_tasks WHERE agent_id=?1 AND proactive_level IS NOT NULL",
            [agent.to_string()],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((level, instructions, room, profile, creator, token, interval, enabled, next)) = row
    else {
        return Ok(None);
    };
    let level = match level.as_str() {
        "low" => ProactivityLevel::Low,
        "medium" => ProactivityLevel::Medium,
        "high" => ProactivityLevel::High,
        _ => return Err(Error::Storage),
    };
    let authorized = match collaboration::token_actor(tx, uuid(token)?)? {
        Some(actor) if actor.user_id.to_string() == creator && actor.admin().is_ok() => {
            match schedules::validate_binding(tx, &actor, uuid(room)?, agent, uuid(profile)?) {
                Ok(_) => true,
                Err(error) if error.stops_server() => return Err(error),
                Err(_) => false,
            }
        }
        _ => false,
    };
    Ok(Some(AgentProactivity {
        agent_id: agent,
        level,
        enabled: enabled && authorized,
        instructions,
        interval_seconds: interval,
        next_run_at: next,
    }))
}

/// Whether this task is a background run of a proactive agent.
pub(super) fn is_background_task(tx: &rusqlite::Connection, task: Uuid) -> Result<bool> {
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM scheduled_agent_occurrences o JOIN scheduled_agent_tasks s ON s.id=o.schedule_id WHERE o.task_id=?1 AND s.proactive_level IS NOT NULL)",
        [task.to_string()],
        |r| r.get(0),
    )
    .map_err(storage)
}

impl OrgStore {
    pub fn agent_proactivity(&self, actor: &Principal) -> Result<Vec<AgentProactivity>> {
        actor.admin()?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let agents = {
            let mut statement = tx
                .prepare("SELECT agent_id FROM scheduled_agent_tasks WHERE proactive_level IS NOT NULL AND agent_id NOT IN (SELECT agent_id FROM removed_agents) ORDER BY agent_id")
                .map_err(storage)?;
            statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(storage)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let mut values = Vec::with_capacity(agents.len());
        for agent in agents {
            values.extend(view(&tx, uuid(agent)?)?);
        }
        tx.commit().map_err(storage)?;
        Ok(values)
    }

    /// Creates, renews or turns off the agent's managed schedule.
    pub fn set_agent_proactivity(
        &mut self,
        actor: &Principal,
        agent: Uuid,
        request: &SetAgentProactivity,
    ) -> Result<AgentProactivity> {
        actor.admin()?;
        let level = level_key(request.level);
        if level.is_some() {
            validate_enable(request)?;
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let owner: String = tx
            .query_row(
                "SELECT p.owner_user_id FROM agents a JOIN profiles p ON p.id=a.profile_id WHERE a.id=?1 AND a.id NOT IN (SELECT agent_id FROM removed_agents)",
                [agent.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM scheduled_agent_tasks WHERE agent_id=?1 AND proactive_level IS NOT NULL",
                [agent.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        let existing = existing.map(uuid).transpose()?;
        let id = match level {
            None => {
                let id = existing.ok_or(Error::NotFound)?;
                tx.execute(
                    "UPDATE scheduled_agent_tasks SET enabled=0,revision=revision+1 WHERE id=?1",
                    [id.to_string()],
                )
                .map_err(storage)?;
                id
            }
            Some(level) => {
                // The owner's consent is the grant; nobody else can give it for them.
                if owner == actor.user_id.to_string() {
                    collaboration::set_consent(&tx, actor, agent, true)?;
                }
                let (room, profile): (String, String) = tx
                    .query_row(
                        "SELECT r.id,a.profile_id FROM collaboration_rooms r,agents a WHERE r.kind='organization' AND a.id=?1",
                        [agent.to_string()],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .map_err(storage)?;
                schedules::validate_binding(
                    &tx,
                    actor,
                    uuid(room.clone())?,
                    agent,
                    uuid(profile.clone())?,
                )?;
                let clock = now()?;
                let next = clock + FIRST_RUN_DELAY_SECONDS;
                let per_hour = 3_600_u32.div_ceil(request.interval_seconds).clamp(1, 8);
                if let Some(id) = existing {
                    tx.execute(
                        "UPDATE scheduled_agent_tasks SET room_id=?1,profile_id=?2,created_by=?3,authorization_token_id=?4,prompt=?5,interval_seconds=?6,max_runs_per_hour=?7,allow_unknown_budget=1,enabled=1,next_run_at=?8,proactive_level=?9,revision=revision+1 WHERE id=?10",
                        params![room,profile,actor.user_id.to_string(),actor.token_id.to_string(),request.instructions,request.interval_seconds,per_hour,next,level,id.to_string()],
                    )
                    .map_err(storage)?;
                    id
                } else {
                    let count: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM scheduled_agent_tasks WHERE enabled=1 OR created_at>?1",
                            [clock - schedules::SCHEDULE_COUNT_WINDOW_SECONDS],
                            |r| r.get(0),
                        )
                        .map_err(storage)?;
                    if count >= schedules::MAX_SCHEDULES {
                        return Err(Error::InvalidInput);
                    }
                    let id = Uuid::new_v4();
                    tx.execute(
                        "INSERT INTO scheduled_agent_tasks(id,room_id,agent_id,profile_id,created_by,authorization_token_id,prompt,interval_seconds,max_runs_per_hour,allow_unknown_budget,enabled,next_run_at,revision,created_at,proactive_level) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,1,1,?10,0,?11,?12)",
                        params![id.to_string(),room,agent.to_string(),profile,actor.user_id.to_string(),actor.token_id.to_string(),request.instructions,request.interval_seconds,per_hour,next,clock,level],
                    )
                    .map_err(storage)?;
                    id
                }
            }
        };
        // Work queued under the previous revision could only fail at claim.
        schedules::fail_pending_occurrences(&tx, id)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            if level.is_some() {
                "agent.proactivity_enabled"
            } else {
                "agent.proactivity_disabled"
            },
            &agent.to_string(),
        )?;
        let value = view(&tx, agent)?.ok_or(Error::Storage)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// The trusted brief for a task, or none. Room, mail, webhook and bridge work gets none.
    pub fn proactivity_for_task(&self, task: Uuid) -> Result<Option<ProactiveBrief>> {
        let background = is_background_task(&self.conn, task)?;
        let sql = if background {
            "SELECT s.prompt FROM scheduled_agent_occurrences o JOIN scheduled_agent_tasks s ON s.id=o.schedule_id WHERE o.task_id=?1"
        } else {
            "SELECT s.prompt FROM tasks t JOIN scheduled_agent_tasks s ON s.agent_id=t.agent_id WHERE t.id=?1 AND t.from_person=1 AND s.proactive_level IS NOT NULL AND s.enabled=1"
        };
        let instructions: Option<String> = self
            .conn
            .query_row(sql, [task.to_string()], |r| r.get(0))
            .optional()
            .map_err(storage)?;
        Ok(instructions.map(|instructions| ProactiveBrief {
            instructions,
            background,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope, Secret, collaboration::PROACTIVE_TRIGGER};

    fn request(level: ProactivityLevel) -> SetAgentProactivity {
        SetAgentProactivity {
            level,
            instructions: "Check the build and report".into(),
            interval_seconds: 900,
            consent: true,
        }
    }

    fn state(org: &OrgStore, task: Uuid) -> String {
        org.conn
            .query_row(
                "SELECT state FROM tasks WHERE id=?1",
                [task.to_string()],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn occurrence(org: &OrgStore) -> Uuid {
        uuid(
            org.conn
                .query_row(
                    "SELECT task_id FROM scheduled_agent_occurrences ORDER BY rowid DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn proactive_agent_runs_once_at_a_time_and_may_stay_silent() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut org = store.open(id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let agent = org.agents(&owner).unwrap()[0].id;
        let room = org.collaboration_rooms(&owner).unwrap()[0].id;

        let mut bad = request(ProactivityLevel::Medium);
        bad.consent = false;
        assert!(matches!(
            org.set_agent_proactivity(&owner, agent, &bad),
            Err(Error::InvalidInput)
        ));
        bad = request(ProactivityLevel::Medium);
        bad.interval_seconds = 599;
        assert!(matches!(
            org.set_agent_proactivity(&owner, agent, &bad),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            org.set_agent_proactivity(&owner, agent, &request(ProactivityLevel::Off)),
            Err(Error::NotFound)
        ));

        org.set_agent_proactivity(&owner, agent, &request(ProactivityLevel::Low))
            .unwrap();
        let saved = org
            .set_agent_proactivity(&owner, agent, &request(ProactivityLevel::Medium))
            .unwrap();
        assert!(saved.enabled);
        assert_eq!(org.scheduled_agent_tasks(&owner).unwrap().len(), 1);
        assert_eq!(
            org.scheduled_agent_tasks(&owner).unwrap()[0].max_runs_per_hour,
            4
        );

        let due = saved.next_run_at;
        assert_eq!(org.dispatch_due_scheduled_agent_tasks_at(due).unwrap(), 1);
        let task = occurrence(&org);
        assert_eq!(
            org.task(&owner, task).unwrap().input,
            "Check the build and report"
        );
        // The open run blocks the next slot and pushes it forward.
        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(due + 900)
                .unwrap(),
            0
        );
        assert_eq!(
            org.agent_proactivity(&owner).unwrap()[0].next_run_at,
            due + 1800
        );
        // The trigger is owned, so automatic collaboration never picks it up.
        let mut policy = org.proactive_collaboration_policy(&owner).unwrap();
        policy.enabled = true;
        org.set_proactive_collaboration_policy(&owner, &policy)
            .unwrap();
        org.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=9999999999",
                [],
            )
            .unwrap();
        assert_eq!(org.dispatch_collaboration(None).unwrap(), 0);
        policy = org.proactive_collaboration_policy(&owner).unwrap();
        policy.enabled = false;
        org.set_proactive_collaboration_policy(&owner, &policy)
            .unwrap();

        assert_eq!(org.claim().unwrap().unwrap().id, task);
        assert!(org.proactivity_for_task(task).unwrap().unwrap().background);
        assert!(
            org.complete_collaboration_task(task, "`BOTBOOK_NOTHING`.")
                .unwrap()
        );
        assert_eq!(state(&org, task), "completed");
        let messages = org.room_messages(&owner, room, None, 20).unwrap().messages;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, PROACTIVE_TRIGGER);

        assert_eq!(
            org.dispatch_due_scheduled_agent_tasks_at(due + 1800)
                .unwrap(),
            1
        );
        let second = org.claim().unwrap().unwrap().id;
        // Only the current trigger reaches the model.
        let context = org.collaboration_context_for_task(second).unwrap().unwrap();
        assert_eq!(context.messages.len(), 1);
        assert_eq!(context.messages[0].id, context.trigger_message_id);
        assert!(
            org.complete_collaboration_task(second, "Build is red")
                .unwrap()
        );
        let messages = org.room_messages(&owner, room, None, 20).unwrap().messages;
        assert_eq!(messages.last().unwrap().content, "Build is red");

        // A person's chat carries the brief; a room message does not.
        let chat = org
            .enqueue_from_person(
                &owner,
                &botbook_core::EnqueueRequest {
                    input: "hello",
                    shared: false,
                    approval: false,
                    key: "chat",
                    execution: &botbook_core::Execution::Agent,
                    agent_id: None,
                    session_id: None,
                    channel_id: None,
                },
                false,
            )
            .unwrap();
        assert!(
            !org.proactivity_for_task(chat.id)
                .unwrap()
                .unwrap()
                .background
        );
        let machine = org
            .enqueue(&owner, "hello", false, false, "machine")
            .unwrap();
        assert_eq!(org.proactivity_for_task(machine.id).unwrap(), None);

        let off = org
            .set_agent_proactivity(&owner, agent, &request(ProactivityLevel::Off))
            .unwrap();
        assert!(!off.enabled);
        assert_eq!(off.level, ProactivityLevel::Medium);
        assert_eq!(org.proactivity_for_task(chat.id).unwrap(), None);
        org.verify_audit().unwrap();
    }

    #[test]
    fn disabled_row_stops_a_queued_run_at_claim() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut org = store.open(id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let agent = org.agents(&owner).unwrap()[0].id;
        let saved = org
            .set_agent_proactivity(&owner, agent, &request(ProactivityLevel::High))
            .unwrap();
        org.dispatch_due_scheduled_agent_tasks_at(saved.next_run_at)
            .unwrap();
        let task = occurrence(&org);
        org.conn
            .execute("UPDATE scheduled_agent_tasks SET enabled=0", [])
            .unwrap();
        // The daemon asks for the profile before anything runs; authority is rechecked there.
        assert_eq!(org.claim().unwrap().unwrap().id, task);
        assert!(matches!(org.profile_for_task(task), Err(Error::Forbidden)));
    }

    #[test]
    fn only_admins_and_never_on_another_persons_profile() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut org = store.open(id).unwrap();
        let owner = org.authenticate(&token).unwrap();
        let agent = org.agents(&owner).unwrap()[0].id;
        let mut user = |name: &str, role, scope| {
            let token = org
                .create_user(
                    &owner,
                    name,
                    &Secret::new("a long password".into()),
                    role,
                    scope,
                )
                .unwrap();
            org.authenticate(&token).unwrap()
        };
        let member = user("member", Role::Member, Scope::Write);
        let admin = user("admin", Role::Admin, Scope::Admin);
        assert!(matches!(
            org.set_agent_proactivity(&member, agent, &request(ProactivityLevel::Low)),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            org.agent_proactivity(&member),
            Err(Error::Forbidden)
        ));
        org.conn
            .execute("UPDATE profiles SET kind='claude_cli'", [])
            .unwrap();
        assert!(matches!(
            org.set_agent_proactivity(&admin, agent, &request(ProactivityLevel::Low)),
            Err(Error::Forbidden)
        ));
        assert!(org.agent_proactivity(&owner).unwrap().is_empty());
    }

    #[test]
    fn migration_65_adds_the_proactivity_column() {
        let (_dir, store, id, _token) = crate::tests::fixture();
        let org = store.open(id).unwrap();
        org.conn
            .execute_batch("DROP INDEX scheduled_agent_tasks_proactive; ALTER TABLE scheduled_agent_tasks DROP COLUMN proactive_level; PRAGMA user_version=65;")
            .unwrap();
        drop(org);
        let org = store.open(id).unwrap();
        let (version, columns): (i64, i64) = org
            .conn
            .query_row(
                "SELECT (SELECT user_version FROM pragma_user_version),(SELECT COUNT(*) FROM pragma_table_info('scheduled_agent_tasks') WHERE name='proactive_level')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((version, columns), (crate::SCHEMA_VERSION, 1));
    }
}
