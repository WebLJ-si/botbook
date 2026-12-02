//! Letta memory servers and their links to agents and departments (administrators only).
//! The API key is accepted on write and never returned.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::{Error, Secret, Uuid, letta::*};
use botbook_store::letta::LettaKeyChange;
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateLettaServer {
    name: String,
    base_url: String,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    api_key: Option<Secret>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdateLettaServer {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    /// A new key replaces the stored one.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    api_key: Option<Secret>,
    #[serde(default)]
    clear_key: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetLettaLinks {
    links: Vec<LettaLinkInput>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/letta",params(("org"=Uuid,Path)),responses((status=200,body=LettaOverview),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<LettaOverview>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.letta_overview(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(post,path="/v1/orgs/{org}/letta",params(("org"=Uuid,Path)),request_body=CreateLettaServer,responses((status=201,body=LettaServerView),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateLettaServer>, JsonRejection>,
) -> Result<(StatusCode, Json<LettaServerView>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let created = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.create_letta_server(&actor, &body.name, &body.base_url, body.api_key.as_ref())
    })
    .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/letta/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),request_body=UpdateLettaServer,responses((status=200,body=LettaServerView),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
pub(super) async fn update(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdateLettaServer>, JsonRejection>,
) -> Result<Json<LettaServerView>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let key = match (body.api_key, body.clear_key) {
        (Some(_), true) => return Err(Error::InvalidInput.into()),
        (Some(key), false) => LettaKeyChange::Set(key),
        (None, true) => LettaKeyChange::Clear,
        (None, false) => LettaKeyChange::Keep,
    };
    let updated = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_letta_server(
            &actor,
            id,
            body.name.as_deref(),
            body.base_url.as_deref(),
            key,
        )
    })
    .await?;
    Ok(Json(updated))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/letta/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.delete_letta_server(&actor, id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put,path="/v1/orgs/{org}/letta/links/{kind}/{id}",params(("org"=Uuid,Path),("kind"=LettaSubject,Path),("id"=Uuid,Path)),request_body=SetLettaLinks,responses((status=204),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn set_links(
    State(state): State<ApiState>,
    Path((org, kind, id)): Path<(Uuid, LettaSubject, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetLettaLinks>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.set_letta_links(&actor, kind, id, &body.links)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/letta/effective/{agent}",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=Vec<LettaEffectiveServer>),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn effective(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Vec<LettaEffectiveServer>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.letta_effective_for(&actor, agent)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/letta", get(list).post(create))
        .route("/v1/orgs/{org}/letta/{id}", put(update).delete(remove))
        .route("/v1/orgs/{org}/letta/links/{kind}/{id}", put(set_links))
        .route("/v1/orgs/{org}/letta/effective/{agent}", get(effective))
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
    async fn letta_routes_require_an_admin_are_audited_and_never_return_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("Letta", "owner", &Secret::new("owner password 123".into()))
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
        assert!(spec["paths"]["/v1/orgs/{org}/letta"]["post"].is_object());
        assert!(spec["paths"]["/v1/orgs/{org}/letta/links/{kind}/{id}"]["put"].is_object());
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
        let list = format!("/v1/orgs/{org}/letta");
        let create = r#"{"name":"Memory","base_url":"https://letta.example.com","api_key":"sk-letta-secret"}"#;
        assert_eq!(
            call("POST", list.clone(), create.into(), None)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        for (method, path) in [("GET", list.clone()), ("POST", list.clone())] {
            let status = call(
                method,
                path,
                create.into(),
                Some(member.expose().to_owned()),
            )
            .await
            .status();
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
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
        let created = String::from_utf8(
            to_bytes(response.into_body(), 65536)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        let created: serde_json::Value = serde_json::from_str(&created).unwrap();
        assert_eq!(created["has_key"], true);
        let id = created["id"].as_str().unwrap().to_owned();
        let links = format!("/v1/orgs/{org}/letta/links/agent/{agent}");
        let body = format!(r#"{{"links":[{{"server_id":"{id}","access":"read_write"}}]}}"#);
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
        for path in [
            list.clone(),
            format!("/v1/orgs/{org}/letta/effective/{agent}"),
        ] {
            let response = call("GET", path, String::new(), Some(token.expose().into())).await;
            assert_eq!(response.status(), StatusCode::OK);
            let text = String::from_utf8(
                to_bytes(response.into_body(), 65536)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert!(text.contains("letta.example.com") && !text.contains("sk-letta-secret"));
        }
        assert_eq!(
            call(
                "DELETE",
                format!("{list}/{id}"),
                String::new(),
                Some(member.expose().into())
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(
                "DELETE",
                format!("{list}/{id}"),
                String::new(),
                Some(token.expose().into())
            )
            .await
            .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(db.verify_audit().unwrap(), before + 3);
    }
}
