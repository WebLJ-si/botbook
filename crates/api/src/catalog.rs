//! Universal Skills & Plugins catalog (humans & agents can add and assign to agents/departments).
//! Persisted strictly under DATA_DIR/organizations/<org>/catalog.json.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::{Error, Uuid};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path as FsPath, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use utoipa::ToSchema;

const MAX_CONTENT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UniversalCatalogItem {
    pub id: Uuid,
    pub kind: String,
    pub name: String,
    pub description: String,
    pub content: String,
    pub created_by: String,
    pub assigned_agent_ids: Vec<Uuid>,
    pub assigned_department_ids: Vec<Uuid>,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCatalogItemRequest {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub content: String,
    #[serde(default)]
    pub created_by: Option<String>,
    #[serde(default)]
    pub assigned_agent_ids: Vec<Uuid>,
    #[serde(default)]
    pub assigned_department_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCatalogItemRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub assigned_agent_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    pub assigned_department_ids: Option<Vec<Uuid>>,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn catalog_path(root: &FsPath, org: Uuid) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join("catalog.json")
}

fn load_catalog(root: &FsPath, org: Uuid) -> Result<Vec<UniversalCatalogItem>, Error> {
    let path = catalog_path(root, org);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(Error::Storage),
    }
}

fn save_catalog(root: &FsPath, org: Uuid, items: &[UniversalCatalogItem]) -> Result<(), Error> {
    let path = catalog_path(root, org);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| Error::Storage)?;
    }
    let bytes = serde_json::to_vec_pretty(items).map_err(|_| Error::Storage)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| Error::Storage)?;
    std::fs::rename(&tmp, &path).map_err(|_| Error::Storage)?;
    Ok(())
}

#[utoipa::path(get,path="/v1/orgs/{org}/catalog",params(("org"=Uuid,Path)),responses((status=200,body=Vec<UniversalCatalogItem>),(status=401)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<UniversalCatalogItem>>, ApiError> {
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    let items = tokio::task::spawn_blocking(move || load_catalog(&root, org))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(Json(items))
}

#[utoipa::path(post,path="/v1/orgs/{org}/catalog",params(("org"=Uuid,Path)),request_body=CreateCatalogItemRequest,responses((status=201,body=UniversalCatalogItem),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateCatalogItemRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<UniversalCatalogItem>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let kind = body.kind.trim().to_ascii_lowercase();
    let name = body.name.trim().to_owned();
    if !matches!(kind.as_str(), "skill" | "plugin")
        || name.is_empty()
        || name.len() > 100
        || body.description.len() > 500
        || body.content.is_empty()
        || body.content.len() > MAX_CONTENT_BYTES
    {
        return Err(Error::InvalidInput.into());
    }
    let root = state.store.root().to_path_buf();
    let actor_label = db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()?;
        Ok(actor.user_id.to_string())
    })
    .await?;
    let created_by = body
        .created_by
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s.len() <= 80)
        .unwrap_or(actor_label);
    let item = tokio::task::spawn_blocking(move || -> Result<UniversalCatalogItem, Error> {
        let mut items = load_catalog(&root, org)?;
        let item = UniversalCatalogItem {
            id: Uuid::new_v4(),
            kind,
            name,
            description: body.description.trim().to_owned(),
            content: body.content,
            created_by,
            assigned_agent_ids: body.assigned_agent_ids,
            assigned_department_ids: body.assigned_department_ids,
            updated_at: now_unix(),
        };
        items.push(item.clone());
        save_catalog(&root, org, &items)?;
        Ok(item)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok((StatusCode::CREATED, Json(item)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/catalog/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),request_body=UpdateCatalogItemRequest,responses((status=200,body=UniversalCatalogItem),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn update(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdateCatalogItemRequest>, JsonRejection>,
) -> Result<Json<UniversalCatalogItem>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()
    })
    .await?;
    let updated = tokio::task::spawn_blocking(move || -> Result<UniversalCatalogItem, Error> {
        let mut items = load_catalog(&root, org)?;
        let item = items
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or(Error::NotFound)?;
        if let Some(name) = body.name {
            let t = name.trim();
            if t.is_empty() || t.len() > 100 {
                return Err(Error::InvalidInput);
            }
            item.name = t.to_owned();
        }
        if let Some(desc) = body.description {
            if desc.len() > 500 {
                return Err(Error::InvalidInput);
            }
            item.description = desc.trim().to_owned();
        }
        if let Some(content) = body.content {
            if content.is_empty() || content.len() > MAX_CONTENT_BYTES {
                return Err(Error::InvalidInput);
            }
            item.content = content;
        }
        if let Some(agents) = body.assigned_agent_ids {
            item.assigned_agent_ids = agents;
        }
        if let Some(depts) = body.assigned_department_ids {
            item.assigned_department_ids = depts;
        }
        item.updated_at = now_unix();
        let cloned = item.clone();
        save_catalog(&root, org, &items)?;
        Ok(cloned)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(Json(updated))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/catalog/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.admin()
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let mut items = load_catalog(&root, org)?;
        let before = items.len();
        items.retain(|v| v.id != id);
        if items.len() == before {
            return Err(Error::NotFound);
        }
        save_catalog(&root, org, &items)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/catalog", get(list).post(create))
        .route("/v1/orgs/{org}/catalog/{id}", put(update).delete(remove))
}
