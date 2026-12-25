use super::*;
use crate::Store;
use botbook_core::{DriverKind, EnqueueRequest, Execution, Secret};

#[test]
fn unknown_origin_is_untrusted_and_left_out_of_a_persons_run_and_page_reading_is_off_until_chosen()
{
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path()).unwrap();
    let (org, token) = store
        .bootstrap("Taint", "owner", &Secret::new("taint test password".into()))
        .unwrap();
    let mut db = store.open(org).unwrap();
    let owner = db.authenticate(&token).unwrap();
    let profile = db
        .create_profile(&owner, "taint", DriverKind::Mock, false)
        .unwrap();
    let agent = db.create_agent(&owner, "reader", profile.id).unwrap().id;
    let session = db
        .create_session(&owner, Some(agent), "chat", false)
        .unwrap();
    let request = |input, key| EnqueueRequest {
        input,
        shared: false,
        approval: false,
        key,
        execution: &Execution::Mock,
        agent_id: Some(agent),
        session_id: Some(session.id),
        channel_id: None,
    };
    let outside = db
        .enqueue_request(&owner, &request("outside words", "a"))
        .unwrap();
    let mine = db
        .enqueue_from_person(&owner, &request("my words", "b"), false)
        .unwrap();

    assert!(db.task_is_untrusted(outside.id).unwrap());
    assert_eq!(db.web_access_for_task(outside.id).unwrap(), WebAccess::Off);
    assert!(!db.task_is_untrusted(mine.id).unwrap());
    let history = serde_json::to_string(&db.context_for_worker(mine.id).unwrap()).unwrap();
    assert!(!history.contains("outside words"));
    assert!(db.task_is_untrusted(Uuid::new_v4()).unwrap());

    let access = |db: &crate::OrgStore| db.web_access_for_task(mine.id).unwrap();
    assert_eq!(access(&db), WebAccess::Search);
    assert!(db.web_fetch_agents(&owner).unwrap().is_empty());
    db.update_ui_document(
        &owner,
        UiDocument::AgentSettings,
        |s: &mut AgentSettings| {
            s.web_fetch.insert(agent, true);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(access(&db), WebAccess::Full);
    db.update_ui_document(
        &owner,
        UiDocument::AgentSettings,
        |s: &mut AgentSettings| {
            s.web_off.insert(agent);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(access(&db), WebAccess::Off);

    // An answer written after using the web is outside content for every later run.
    let next = db
        .enqueue_from_person(&owner, &request("and then", "c"), false)
        .unwrap();
    assert!(!db.task_output_is_untrusted(mine.id).unwrap());
    db.mark_task_web_used(mine.id).unwrap();
    assert!(db.task_output_is_untrusted(mine.id).unwrap());
    assert!(!db.task_is_untrusted(mine.id).unwrap());
    assert!(!db.task_is_untrusted(next.id).unwrap());
    let history = serde_json::to_string(&db.context_for_worker(next.id).unwrap()).unwrap();
    assert!(!history.contains("my words"));
}
