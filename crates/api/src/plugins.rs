//! Claude Code and Codex plugins and their links to agents and departments (administrators only).
//! Plugins are stored as plain references; the server never fetches or runs them.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::{Error, Uuid, plugins::*};
use botbook_store::plugins::PluginChange;
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CreatePlugin {
    name: String,
    provider: PluginProvider,
    source: String,
    #[serde(default)]
    note: String,
    #[serde(default = "enabled_by_default")]
    enabled: bool,
}
fn enabled_by_default() -> bool {
    true
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdatePlugin {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    provider: Option<PluginProvider>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetPluginLinks {
    plugin_ids: Vec<Uuid>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/plugins",params(("org"=Uuid,Path)),responses((status=200,body=PluginOverview),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<PluginOverview>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.plugin_overview(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/plugins",params(("org"=Uuid,Path)),request_body=CreatePlugin,responses((status=201,body=PluginView),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreatePlugin>, JsonRejection>,
) -> Result<(StatusCode, Json<PluginView>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let created = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_plugin(
            &actor,
            &body.name,
            body.provider,
            &body.source,
            &body.note,
            body.enabled,
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/plugins/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),request_body=UpdatePlugin,responses((status=200,body=PluginView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn update(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdatePlugin>, JsonRejection>,
) -> Result<Json<PluginView>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let updated = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_plugin(
            &actor,
            id,
            PluginChange {
                name: body.name.as_deref(),
                provider: body.provider,
                source: body.source.as_deref(),
                note: body.note.as_deref(),
                enabled: body.enabled,
            },
        )
    })
    .await?;
    Ok(Json(updated))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/plugins/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.delete_plugin(&actor, id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put,path="/v1/orgs/{org}/plugins/links/{kind}/{id}",params(("org"=Uuid,Path),("kind"=PluginSubject,Path),("id"=Uuid,Path)),request_body=SetPluginLinks,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set_links(
    State(state): State<ApiState>,
    Path((org, kind, id)): Path<(Uuid, PluginSubject, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetPluginLinks>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_plugin_links(&actor, kind, id, &body.plugin_ids)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/plugins/effective/{agent}",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=Vec<EffectivePlugin>),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn effective(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Vec<EffectivePlugin>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.plugins_effective_for(&actor, agent)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/plugins", get(list).post(create))
        .route("/v1/orgs/{org}/plugins/{id}", put(update).delete(remove))
        .route("/v1/orgs/{org}/plugins/links/{kind}/{id}", put(set_links))
        .route("/v1/orgs/{org}/plugins/effective/{agent}", get(effective))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use tower::ServiceExt;

    #[tokio::test]
    async fn plugin_routes_require_an_admin_and_writes_are_audited() {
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
        let member = db
            .create_user(
                &owner,
                "ana",
                &Secret::new("member password 123".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let agent = db.agents(&owner).unwrap()[0].id;
        let app = crate::router(store);
        let spec = crate::openapi();
        assert!(spec["paths"]["/v1/orgs/{org}/plugins"]["post"].is_object());
        assert!(spec["paths"]["/v1/orgs/{org}/plugins/links/{kind}/{id}"]["put"].is_object());
        let call = |method: &'static str, path: String, body: String, token: Option<String>| {
            let app = app.clone();
            async move {
                let mut request = Request::builder()
                    .method(method)
                    .uri(path)
                    .header("content-type", "application/json");
                if let Some(token) = token {
                    request = request.header("authorization", format!("Bearer {token}"));
                }
                app.oneshot(request.body(Body::from(body)).unwrap())
                    .await
                    .unwrap()
            }
        };
        let list = format!("/v1/orgs/{org}/plugins");
        let create = r#"{"name":"Docs","provider":"claude_code","source":"docs@market"}"#;
        assert_eq!(
            call("POST", list.clone(), create.into(), None)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        for method in ["GET", "POST"] {
            let status = call(
                method,
                list.clone(),
                create.into(),
                Some(member.expose().to_owned()),
            )
            .await
            .status();
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let bad = r#"{"name":"Bad","provider":"codex","source":"a b;c"}"#;
        assert_eq!(
            call(
                "POST",
                list.clone(),
                bad.into(),
                Some(token.expose().into())
            )
            .await
            .status(),
            StatusCode::BAD_REQUEST
        );
        let before = db.verify_audit().unwrap();
        let response = call(
            "POST",
            list.clone(),
            create.into(),
            Some(token.expose().into()),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(db.verify_audit().unwrap(), before + 1);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
        let id = created["id"].as_str().unwrap().to_owned();
        let links = format!("/v1/orgs/{org}/plugins/links/agent/{agent}");
        let body = format!(r#"{{"plugin_ids":["{id}"]}}"#);
        assert_eq!(
            call(
                "PUT",
                links.clone(),
                body.clone(),
                Some(member.expose().into())
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call("PUT", links, body, Some(token.expose().into()))
                .await
                .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(db.verify_audit().unwrap(), before + 2);
        let effective = call(
            "GET",
            format!("/v1/orgs/{org}/plugins/effective/{agent}"),
            String::new(),
            Some(token.expose().into()),
        )
        .await;
        assert_eq!(effective.status(), StatusCode::OK);
        let effective: serde_json::Value =
            serde_json::from_slice(&to_bytes(effective.into_body(), 65536).await.unwrap()).unwrap();
        assert_eq!(effective.as_array().unwrap().len(), 1);
        let one = format!("{list}/{id}");
        assert_eq!(
            call(
                "DELETE",
                one.clone(),
                String::new(),
                Some(member.expose().into())
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call("DELETE", one, String::new(), Some(token.expose().into()))
                .await
                .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(db.verify_audit().unwrap(), before + 3);
    }
}
