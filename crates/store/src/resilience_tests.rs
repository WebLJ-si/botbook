//! One failing row must not stop the queue or the other rows of a batch.
use crate::webhooks::InboundWebhookSetup;
use crate::*;
use botbook_core::{
    CreateScheduledAgentTask, EnqueueRequest, Error, Execution, Principal, Role, Scope, Secret,
    SetScheduledAgentTaskEnabled, Uuid,
};
use hmac::{KeyInit, Mac};
use rusqlite::params;

const HOOK_SECRET: &str = "a sufficiently long fixture secret with entropy";

struct Fixture {
    _directory: tempfile::TempDir,
    store: Store,
    id: Uuid,
    org: OrgStore,
    owner: Principal,
}

fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::new(directory.path()).unwrap();
    let (id, token) = store
        .bootstrap("Test", "owner", &Secret::new("password for tests".into()))
        .unwrap();
    let org = store.open(id).unwrap();
    let owner = org.authenticate(&token).unwrap();
    Fixture {
        _directory: directory,
        store,
        id,
        org,
        owner,
    }
}

fn member(org: &mut OrgStore, owner: &Principal) -> Principal {
    let token = org
        .create_user(
            owner,
            "paid-owner",
            &Secret::new("synthetic fixture password".into()),
            Role::Member,
            Scope::Write,
        )
        .unwrap();
    org.authenticate(&token).unwrap()
}

fn extra_agent(org: &mut OrgStore, owner: Uuid, name: &str, kind: &str) -> Uuid {
    let profile = Uuid::new_v4();
    let agent = Uuid::new_v4();
    org.conn
        .execute(
            "INSERT INTO profiles(id,kind,subscription_opt_in,name,owner_user_id) VALUES(?1,?2,0,?3,?4)",
            params![profile.to_string(), kind, format!("profile-{name}"), owner.to_string()],
        )
        .unwrap();
    org.conn
        .execute(
            "INSERT INTO agents(id,profile_id,name,default_route_selection) VALUES(?1,?2,?3,'cost_aware')",
            params![agent.to_string(), profile.to_string(), name],
        )
        .unwrap();
    agent
}

fn enable_collaboration(org: &mut OrgStore, owner: &Principal) {
    let mut policy = org.proactive_collaboration_policy(owner).unwrap();
    policy.enabled = true;
    policy.interval_seconds = 300;
    policy.max_turns = 2;
    policy.cooldown_seconds = 30;
    policy.max_tasks_per_hour = 16;
    policy.allow_unknown_subscription_quota = true;
    org.set_proactive_collaboration_policy(owner, &policy)
        .unwrap();
    org.conn
        .execute(
            "UPDATE proactive_collaboration_policy SET last_proactive_at=?1 WHERE singleton=1",
            [now().unwrap()],
        )
        .unwrap();
}

#[test]
fn a_revoked_webhook_token_behind_a_bus_request_does_not_stall_the_queue() {
    let mut f = fixture();
    let member = member(&mut f.org, &f.owner);
    let sender = extra_agent(&mut f.org, member.user_id, "paid-sender", "codex_cli");
    let recipient = extra_agent(&mut f.org, member.user_id, "recipient", "mock");
    let room = f
        .org
        .create_group_room(&f.owner, "team", &[sender, recipient])
        .unwrap()
        .id;
    f.org
        .set_lead_delegation_permissions(
            &f.owner,
            &botbook_core::collaboration::LeadDelegationPermissions {
                lead_agent_id: sender,
                allow_create: true,
                allow_remove: true,
                allow_call: true,
                max_children: 2,
                revision: 0,
            },
        )
        .unwrap();
    enable_collaboration(&mut f.org, &f.owner);
    f.org
        .set_agent_collaboration_consent(&member, sender, true)
        .unwrap();
    let grant = f.org.create_token(&f.owner, Scope::Admin, 3600).unwrap();
    let rule_admin = f.org.authenticate(&grant.token).unwrap();
    let hook = f
        .org
        .create_inbound_webhook(
            &rule_admin,
            &InboundWebhookSetup {
                name: "hook",
                room_id: room,
                agent_id: sender,
                signing_secret: &Secret::new(HOOK_SECRET.into()),
            },
        )
        .unwrap();
    f.org
        .set_inbound_webhook_enabled(&rule_admin, hook.id, true, hook.revision)
        .unwrap();
    let stamp = now().unwrap().to_string();
    let body = br#"{"text":"signed task input"}"#;
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(HOOK_SECRET.as_bytes()).unwrap();
    mac.update(b"botbook-webhook-v1\n");
    for part in [
        f.id.to_string(),
        hook.id.to_string(),
        stamp.clone(),
        "event".into(),
    ] {
        mac.update(part.as_bytes());
        mac.update(b"\n");
    }
    mac.update(body);
    let signature: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let task = f
        .org
        .accept_inbound_webhook(
            hook.id,
            &stamp,
            "event",
            &format!("sha256={signature}"),
            body,
        )
        .unwrap()
        .task_id;
    assert_eq!(f.org.claim().unwrap().unwrap().id, task);
    f.org
        .send_agent_request(&member, task, recipient, "r1", &serde_json::json!({}), 3600)
        .unwrap();
    f.org
        .conn
        .execute(
            "UPDATE tokens SET revoked=1 WHERE id=?1",
            [rule_admin.token_id.to_string()],
        )
        .unwrap();
    let unrelated = f
        .org
        .enqueue(&f.owner, "unrelated", false, false, "unrelated")
        .unwrap();
    let claimed = f.org.claim_for_worker().unwrap().unwrap();
    assert_eq!(claimed.task().id, unrelated.id);
}

#[test]
fn a_callers_key_cannot_take_or_block_a_server_task_key() {
    let mut f = fixture();
    let member = member(&mut f.org, &f.owner);
    let agent = extra_agent(&mut f.org, member.user_id, "paid-agent", "codex_cli");
    let room = f
        .org
        .create_group_room(&f.owner, "paid team", &[agent])
        .unwrap()
        .id;
    enable_collaboration(&mut f.org, &f.owner);
    f.org
        .set_agent_collaboration_consent(&member, agent, true)
        .unwrap();
    let message = f
        .org
        .post_human_message(&member, room, "root", "Review this", None)
        .unwrap();
    let key = format!("collaboration:{}:{agent}", message.id);
    let request = |key| EnqueueRequest {
        input: "x",
        shared: false,
        approval: false,
        key,
        execution: &Execution::Mock,
        agent_id: None,
        session_id: None,
        channel_id: None,
    };
    for reserved in [&key, "webhook:a", "scheduled:a", "agent-bus:a", "mail:a"] {
        assert!(matches!(
            f.org.enqueue_request(&member, &request(reserved)),
            Err(Error::InvalidInput)
        ));
    }
    // A row written before the keys were reserved: only its own dispatch is skipped.
    let old = f
        .org
        .enqueue_request(&member, &request("harmless"))
        .unwrap();
    f.org
        .conn
        .execute(
            "UPDATE tasks SET idempotency_key=?1 WHERE id=?2",
            params![key, old.id.to_string()],
        )
        .unwrap();
    assert_eq!(f.org.dispatch_collaboration(None).unwrap(), 0);
    f.org
        .post_human_message(&member, room, "second", "And this", None)
        .unwrap();
    assert_eq!(f.org.dispatch_collaboration(None).unwrap(), 1);
}

#[test]
fn a_task_which_cannot_be_claimed_is_postponed_and_the_next_one_runs() {
    let mut f = fixture();
    let broken = f
        .org
        .enqueue(&f.owner, "broken", false, false, "broken")
        .unwrap();
    let next = f
        .org
        .enqueue(&f.owner, "next", false, false, "next")
        .unwrap();
    f.org
        .conn
        .execute_batch(&format!(
            "CREATE TRIGGER reject_claim BEFORE UPDATE OF state ON tasks WHEN NEW.id='{}' AND NEW.state='running' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
            broken.id
        ))
        .unwrap();
    assert!(f.org.claim_for_worker().is_err());
    let claimed = f.org.claim_for_worker().unwrap().unwrap();
    assert_eq!(claimed.task().id, next.id);
    drop(f.org);
    f.store.open(f.id).unwrap().verify_audit().unwrap();
}

#[test]
fn a_failing_schedule_does_not_stop_the_other_due_schedules() {
    let mut f = fixture();
    let agent = f.org.agents(&f.owner).unwrap()[0].clone();
    let room = f.org.collaboration_rooms(&f.owner).unwrap()[0].id;
    let ids: Vec<Uuid> = ["first", "second"]
        .into_iter()
        .map(|prompt| {
            let schedule = f
                .org
                .create_scheduled_agent_task(
                    &f.owner,
                    &CreateScheduledAgentTask {
                        room_id: room,
                        agent_id: agent.id,
                        profile_id: agent.profile_id,
                        prompt: prompt.into(),
                        interval_seconds: 60,
                        max_runs_per_hour: 1,
                        allow_unknown_budget: false,
                    },
                )
                .unwrap();
            f.org
                .set_scheduled_agent_task_enabled(
                    &f.owner,
                    schedule.id,
                    SetScheduledAgentTaskEnabled {
                        enabled: true,
                        expected_revision: 0,
                        allow_unknown_budget: None,
                    },
                )
                .unwrap();
            schedule.id
        })
        .collect();
    let due: i64 = f
        .org
        .conn
        .query_row(
            "SELECT next_run_at FROM scheduled_agent_tasks WHERE id=?1",
            [ids[0].to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let old = f.org.enqueue(&f.owner, "x", false, false, "x").unwrap();
    f.org
        .conn
        .execute(
            "UPDATE tasks SET idempotency_key=?1 WHERE id=?2",
            params![format!("scheduled:{}:{due}", ids[0]), old.id.to_string()],
        )
        .unwrap();
    assert_eq!(
        f.org
            .dispatch_due_scheduled_agent_tasks_at(due + 1)
            .unwrap(),
        1
    );
}

#[test]
fn an_unreadable_profile_status_is_waited_out_only_so_often() {
    let mut f = fixture();
    let task = f.org.enqueue(&f.owner, "x", false, false, "x").unwrap();
    for deferred in [true, true, true, true, true, false] {
        f.org
            .conn
            .execute("UPDATE tasks SET not_before=0", [])
            .unwrap();
        f.org.claim_for_worker().unwrap().unwrap();
        assert_eq!(f.org.defer_unprobed_profile(task.id).unwrap(), deferred);
    }
}
