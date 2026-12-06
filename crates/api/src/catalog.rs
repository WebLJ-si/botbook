//! Universal Skills & Plugins catalog (humans & agents can add and assign to agents/departments).
//! Persisted transactionally in the organization database.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use botbook_core::{Error, Uuid};
use botbook_store::ui_documents::UiDocument;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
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
    #[serde(rename = "created_by")]
    pub _created_by: Option<String>,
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

#[utoipa::path(get,path="/v1/orgs/{org}/catalog",params(("org"=Uuid,Path)),responses((status=200,body=Vec<UniversalCatalogItem>),(status=401)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<UniversalCatalogItem>>, ApiError> {
    let items = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.ui_document::<Vec<UniversalCatalogItem>>(&actor, UiDocument::Catalog)
    })
    .await?;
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
    let item = db(state.store, org, bearer(&headers)?, move |db, actor| {
        let created_by = actor.user_id.to_string();
        db.update_ui_document(
            &actor,
            UiDocument::Catalog,
            |items: &mut Vec<UniversalCatalogItem>| {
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
                Ok(item)
            },
        )
    })
    .await?;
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
    let updated = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(
            &actor,
            UiDocument::Catalog,
            |items: &mut Vec<UniversalCatalogItem>| {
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
                Ok(cloned)
            },
        )
    })
    .await?;
    Ok(Json(updated))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/catalog/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(
            &actor,
            UiDocument::Catalog,
            |items: &mut Vec<UniversalCatalogItem>| {
                let before = items.len();
                items.retain(|v| v.id != id);
                if items.len() == before {
                    return Err(Error::NotFound);
                }
                Ok(())
            },
        )
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/catalog", get(list).post(create))
        .route("/v1/orgs/{org}/catalog/{id}", put(update).delete(remove))
        // Escaped JSON for 256 KiB of content is larger than the global 40 KiB cap.
        .layer(DefaultBodyLimit::max(1536 * 1024))
}
