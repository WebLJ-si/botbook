//! HTTP contract regressions for the shared configuration mutation boundary.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use botbook_core::{Role, Scope, Secret, Uuid};
use botbook_store::{Store, ui_documents::AgentSettings};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn request(
    app: &axum::Router,
    token: &Secret,
    method: &str,
    path: &str,
    body: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", format!("Bearer {}", token.expose()))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn ui_configuration_writes_require_admin_and_record_real_actor() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path()).unwrap();
    let (org, token) = store
        .bootstrap(
            "Settings",
            "owner",
            &Secret::new("owner test password".into()),
        )
        .unwrap();
    let mut db = store.open(org).unwrap();
    let owner = db.authenticate(&token).unwrap();
    let member = db
        .create_user(
            &owner,
            "member",
            &Secret::new("member test password".into()),
            Role::Member,
            Scope::Write,
        )
        .unwrap();
    let app = crate::router(store.clone());
    let before = db.verify_audit().unwrap();
    for (method, path, body) in [
        (
            "POST",
            format!("/v1/orgs/{org}/catalog"),
            json!({"kind":"skill","name":"test","content":"untrusted"}),
        ),
        (
            "POST",
            format!("/v1/orgs/{org}/vaults"),
            json!({"name":"test"}),
        ),
        (
            "PUT",
            format!("/v1/orgs/{org}/vaults/universal-skill"),
            json!({"name":"test","filename":"test.md","content":"untrusted"}),
        ),
    ] {
        assert_eq!(
            request(&app, &member, method, &path, body).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(db.verify_audit().unwrap(), before);
    let res = request(
        &app,
        &token,
        "POST",
        &format!("/v1/orgs/{org}/catalog"),
        json!({"kind":"skill","name":"test","content":"untrusted","created_by":"forged actor"}),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let item: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(item["created_by"], owner.user_id.to_string());
    assert_eq!(db.verify_audit().unwrap(), before + 1);
}

#[tokio::test]
async fn agent_settings_validate_targets_and_commit_effort_and_model_together() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path()).unwrap();
    let (org, token) = store
        .bootstrap(
            "Settings",
            "owner",
            &Secret::new("owner test password".into()),
        )
        .unwrap();
    let mut db = store.open(org).unwrap();
    let owner = db.authenticate(&token).unwrap();
    let agent = db.agents(&owner).unwrap()[0].id;
    let member = db
        .create_user(
            &owner,
            "member",
            &Secret::new("member test password".into()),
            Role::Member,
            Scope::Write,
        )
        .unwrap();
    let app = crate::router(store.clone());
    let path = format!("/v1/orgs/{org}/agents/{agent}/effort");
    assert_eq!(
        request(&app, &member, "PUT", &path, json!({"effort":"high"}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let before = db.verify_audit().unwrap();
    assert_eq!(
        request(
            &app,
            &token,
            "PUT",
            &path,
            json!({"effort":"high","model":"test-model"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    let settings: AgentSettings = db.worker_agent_settings().unwrap();
    assert_eq!(settings.efforts.get(&agent).unwrap(), "high");
    assert_eq!(settings.models.get(&agent).unwrap(), "test-model");
    assert_eq!(db.verify_audit().unwrap(), before + 1);
    for suffix in ["effort", "dashboard"] {
        let missing = format!("/v1/orgs/{org}/agents/{}/{suffix}", Uuid::new_v4());
        let body = if suffix == "effort" {
            json!({"effort":"high"})
        } else {
            json!({"title":"x","enabled":true,"code":"x"})
        };
        assert_eq!(
            request(&app, &token, "PUT", &missing, body).await.status(),
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(db.verify_audit().unwrap(), before + 1);
}

#[tokio::test]
async fn web_access_is_on_until_an_administrator_turns_it_off() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path()).unwrap();
    let (org, token) = store
        .bootstrap("Web", "owner", &Secret::new("owner test password".into()))
        .unwrap();
    let mut db = store.open(org).unwrap();
    let owner = db.authenticate(&token).unwrap();
    let agent = db.agents(&owner).unwrap()[0].id;
    let member = db
        .create_user(
            &owner,
            "member",
            &Secret::new("member test password".into()),
            Role::Member,
            Scope::Write,
        )
        .unwrap();
    let app = crate::router(store.clone());
    let path = format!("/v1/orgs/{org}/agents/{agent}/effort");
    let listed = async || {
        let list = format!("/v1/orgs/{org}/agents/efforts");
        let res = request(&app, &token, "GET", &list, json!(null)).await;
        let view: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap();
        view["web_off"].clone()
    };
    assert_eq!(listed().await, json!([]));
    let off = json!({"web":false});
    assert_eq!(
        request(&app, &member, "PUT", &path, off.clone())
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let before = db.verify_audit().unwrap();
    for (web, expected) in [(false, json!([agent])), (true, json!([]))] {
        let res = request(&app, &token, "PUT", &path, json!({ "web": web })).await;
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
        assert_eq!(listed().await, expected);
    }
    assert_eq!(db.verify_audit().unwrap(), before + 2);

    let fetch_on = async || {
        let list = format!("/v1/orgs/{org}/agents/efforts");
        let res = request(&app, &token, "GET", &list, json!(null)).await;
        let view: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap();
        view["web_fetch_on"]
            .as_array()
            .unwrap()
            .contains(&json!(agent))
    };
    assert!(!fetch_on().await);
    for chosen in [true, false] {
        let res = request(&app, &token, "PUT", &path, json!({ "web_fetch": chosen })).await;
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
        assert_eq!(fetch_on().await, chosen);
    }
}
