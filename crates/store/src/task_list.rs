//! Visibility is applied before pagination, using the same current room membership as task reads.
use super::{OrgStore, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result, Role,
    task_list::{TaskPage, TaskStateFilter, TaskSummary},
};
use rusqlite::params;

impl OrgStore {
    pub fn list_tasks(
        &self,
        actor: &Principal,
        before: Option<i64>,
        state: Option<TaskStateFilter>,
        limit: u16,
    ) -> Result<TaskPage> {
        actor.read(true)?;
        if before.is_some_and(|cursor| cursor <= 0) || !(1..=100).contains(&limit) {
            return Err(Error::InvalidInput);
        }
        let boundary = before.map_or(i64::MAX, |cursor| cursor - 1);
        let guest = actor.role == Role::Guest;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        // These SQL fragments are internal constants; no caller-controlled SQL is interpolated.
        let state_clause = match state {
            Some(TaskStateFilter::WaitingBus) => {
                "AND EXISTS(SELECT 1 FROM agent_bus_suspensions s JOIN agent_bus_requests b ON b.id=s.request_id WHERE s.task_id=t.id AND b.state IN ('awaiting_approval','queued','delivering'))"
            }
            Some(TaskStateFilter::WaitingQuestion) => {
                "AND EXISTS(SELECT 1 FROM task_chat_question_suspensions s WHERE s.task_id=t.id)"
            }
            Some(TaskStateFilter::Queued) => {
                "AND t.state='queued' AND NOT EXISTS(SELECT 1 FROM agent_bus_suspensions s JOIN agent_bus_requests b ON b.id=s.request_id WHERE s.task_id=t.id AND b.state IN ('awaiting_approval','queued','delivering')) AND NOT EXISTS(SELECT 1 FROM task_chat_question_suspensions s WHERE s.task_id=t.id)"
            }
            Some(_) => "AND t.state=?3",
            None => "AND ?3 IS NULL",
        };
        let shared_clause = if guest { "AND t.shared=1" } else { "" };
        // Private conversations stay with their people; room work, including agent requests,
        // with the room.
        let session_clause = format!(
            "(t.session_id IS NULL OR EXISTS(SELECT 1 FROM sessions s WHERE s.id=t.session_id AND {}))",
            super::sessions::visible_to("?4", "?6")
        );
        let sql = format!(
            "WITH task_rooms(task_id,room_id) AS (SELECT task_id,room_id FROM collaboration_dispatch UNION ALL SELECT task_id,room_id FROM agent_bus_requests) SELECT t.enqueue_seq,t.id,CASE WHEN EXISTS(SELECT 1 FROM agent_bus_suspensions s JOIN agent_bus_requests b ON b.id=s.request_id WHERE s.task_id=t.id AND b.state IN ('awaiting_approval','queued','delivering')) THEN 'waiting_bus' WHEN EXISTS(SELECT 1 FROM task_chat_question_suspensions s WHERE s.task_id=t.id) THEN 'waiting_question' ELSE t.state END,t.shared,json_extract(t.execution,'$.kind'),t.error_key,t.agent_id,t.profile_id,t.session_id,t.created_at FROM tasks t WHERE t.enqueue_seq<=?1 {state_clause} {shared_clause} AND {session_clause} AND (NOT EXISTS(SELECT 1 FROM task_rooms d WHERE d.task_id=t.id) OR (?5=0 AND EXISTS(SELECT 1 FROM task_rooms d JOIN collaboration_rooms r ON r.id=d.room_id WHERE d.task_id=t.id AND (r.kind='organization' OR ?6=1 OR EXISTS(SELECT 1 FROM collaboration_room_members m JOIN agents a ON a.id=m.agent_id JOIN profiles p ON p.id=a.profile_id WHERE m.room_id=r.id AND p.owner_user_id=?4))))) ORDER BY t.enqueue_seq DESC LIMIT ?2"
        );
        let mut statement = tx.prepare(&sql).map_err(storage)?;
        let mut rows = statement
            .query(params![
                boundary,
                i64::from(limit) + 1,
                state.map(TaskStateFilter::key),
                actor.user_id.to_string(),
                guest,
                actor.role.can_admin()
            ])
            .map_err(storage)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(storage)? {
            let sequence: i64 = row.get(0).map_err(storage)?;
            let session: Option<String> = row.get(8).map_err(storage)?;
            found.push((
                sequence,
                TaskSummary {
                    id: uuid(row.get(1).map_err(storage)?)?,
                    state: row.get(2).map_err(storage)?,
                    shared: row.get(3).map_err(storage)?,
                    execution_kind: row.get(4).map_err(storage)?,
                    error: row.get(5).map_err(storage)?,
                    agent_id: uuid(row.get(6).map_err(storage)?)?,
                    profile_id: uuid(row.get(7).map_err(storage)?)?,
                    session_id: session.map(uuid).transpose()?,
                    created_at: row.get(9).map_err(storage)?,
                },
            ));
        }
        let next_before = if found.len() > usize::from(limit) {
            found.pop();
            found.last().map(|(sequence, _)| *sequence)
        } else {
            None
        };
        Ok(TaskPage {
            tasks: found.into_iter().map(|(_, task)| task).collect(),
            next_before,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, Scope, Secret};

    #[test]
    fn metadata_pages_filter_state_and_shared_visibility_without_duplicates_or_content() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let guest_token = db
            .create_user(
                &owner,
                "guest",
                &Secret::new("fixture guest password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let guest = db.authenticate(&guest_token).unwrap();
        let mut expected = Vec::new();
        for n in 0..105 {
            expected.push(
                db.enqueue(
                    &owner,
                    "private listing prompt",
                    n % 3 == 0,
                    n % 2 == 0,
                    &format!("listing-{n}"),
                )
                .unwrap()
                .id,
            );
        }
        let running = db.claim().unwrap().unwrap();
        db.complete(running.id, "private listing answer").unwrap();
        let completed = db
            .list_tasks(&owner, None, Some(TaskStateFilter::Completed), 100)
            .unwrap();
        assert_eq!(completed.tasks.len(), 1);
        assert_eq!(completed.tasks[0].id, running.id);
        let mut actual = Vec::new();
        let mut before = None;
        loop {
            let page = db.list_tasks(&owner, before, None, 50).unwrap();
            assert!(page.tasks.len() <= 50);
            actual.extend(page.tasks.iter().map(|task| task.id));
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        expected.reverse();
        assert_eq!(actual, expected);
        let serialized = serde_json::to_string(&completed).unwrap();
        assert!(!serialized.contains("private listing"));
        assert!(!serialized.contains("\"input\"") && !serialized.contains("\"output\""));
        let visible = db.list_tasks(&guest, None, None, 100).unwrap();
        assert_eq!(visible.tasks.len(), 35);
        assert!(visible.tasks.iter().all(|task| task.shared));
        for (before, limit) in [(Some(0), 50), (Some(-1), 50), (None, 0), (None, 101)] {
            assert!(matches!(
                db.list_tasks(&owner, before, None, limit),
                Err(Error::InvalidInput)
            ));
        }
        let (other, other_token) = store
            .bootstrap(
                "Other",
                "owner",
                &Secret::new("fixture other password".into()),
            )
            .unwrap();
        let other_db = store.open(other).unwrap();
        let outsider = other_db.authenticate(&other_token).unwrap();
        assert!(matches!(
            db.list_tasks(&outsider, None, None, 50),
            Err(Error::Unauthorized)
        ));
        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [owner.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.list_tasks(&owner, None, None, 50),
            Err(Error::Unauthorized)
        ));
    }

    #[test]
    fn private_group_tasks_follow_current_membership_and_room_tasks_never_leak_to_guests() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let member_token = db
            .create_user(
                &owner,
                "member",
                &Secret::new("fixture member password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        let mut member = db.authenticate(&member_token).unwrap();
        let profile = db
            .create_profile(&member, "group-profile", DriverKind::Mock, false)
            .unwrap();
        let agent = db.create_agent(&member, "group-agent", profile.id).unwrap();
        let outsider_token = db
            .create_user(
                &owner,
                "outsider",
                &Secret::new("fixture reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let outsider = db.authenticate(&outsider_token).unwrap();
        let guest_token = db
            .create_user(
                &owner,
                "guest",
                &Secret::new("fixture guest password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let guest = db.authenticate(&guest_token).unwrap();
        let room = db
            .create_group_room(&owner, "Private group", &[agent.id])
            .unwrap();
        db.post_human_message(&owner, room.id, "root", "private group input", None)
            .unwrap();
        let mut policy = db.proactive_collaboration_policy(&owner).unwrap();
        policy.enabled = true;
        policy.max_turns = 1;
        db.set_proactive_collaboration_policy(&owner, &policy)
            .unwrap();
        assert!(db.dispatch_collaboration(None).unwrap() > 0);
        let group_task = uuid(
            db.conn
                .query_row(
                    "SELECT task_id FROM collaboration_dispatch WHERE room_id=?1 LIMIT 1",
                    [room.id.to_string()],
                    |row| row.get(0),
                )
                .unwrap(),
        )
        .unwrap();
        // Exercise room permissions independently of the ordinary shared flag.
        db.conn
            .execute(
                "UPDATE tasks SET shared=1 WHERE id=?1",
                [group_task.to_string()],
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE users SET role='reader' WHERE id=?1",
                [member.user_id.to_string()],
            )
            .unwrap();
        member = db.authenticate(&member_token).unwrap();
        assert!(
            db.list_tasks(&owner, None, None, 100)
                .unwrap()
                .tasks
                .iter()
                .any(|task| task.id == group_task)
        );
        assert!(
            db.list_tasks(&member, None, None, 100)
                .unwrap()
                .tasks
                .iter()
                .any(|task| task.id == group_task)
        );
        for actor in [&outsider, &guest] {
            assert!(
                !db.list_tasks(actor, None, None, 100)
                    .unwrap()
                    .tasks
                    .iter()
                    .any(|task| task.id == group_task)
            );
            assert!(matches!(db.task(actor, group_task), Err(Error::Forbidden)));
        }
        let lead = db
            .agents(&owner)
            .unwrap()
            .into_iter()
            .find(|agent| agent.name == "lead")
            .unwrap();
        db.set_group_members(&owner, room.id, &[lead.id], room.revision)
            .unwrap();
        assert!(
            !db.list_tasks(&member, None, None, 100)
                .unwrap()
                .tasks
                .iter()
                .any(|task| task.id == group_task)
        );
        assert!(matches!(
            db.task(&member, group_task),
            Err(Error::Forbidden)
        ));
    }
}
