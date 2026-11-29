//! Universal Obsidian Vaults + Universal Obsidian Skill (persisted strictly under DATA_DIR).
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

const MAX_SKILL_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UniversalObsidianSkill {
    pub name: String,
    pub filename: String,
    pub content: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ObsidianVault {
    pub id: Uuid,
    pub name: String,
    pub path: String,
    pub description: String,
    pub access_mode: String,
    pub assigned_agent_ids: Vec<Uuid>,
    pub assigned_department_ids: Vec<Uuid>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct VaultsStateView {
    pub vaults: Vec<ObsidianVault>,
    pub universal_skill: Option<UniversalObsidianSkill>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateVaultRequest {
    pub name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub access_mode: Option<String>,
    #[serde(default)]
    pub assigned_agent_ids: Vec<Uuid>,
    #[serde(default)]
    pub assigned_department_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateVaultRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub access_mode: Option<String>,
    #[serde(default)]
    pub assigned_agent_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    pub assigned_department_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetUniversalSkillRequest {
    pub name: String,
    pub filename: String,
    pub content: String,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn store_path(root: &FsPath, org: Uuid) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join("obsidian_vaults.json")
}

fn load_state(root: &FsPath, org: Uuid) -> Result<VaultsStateView, Error> {
    let path = store_path(root, org);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(VaultsStateView::default()),
        Err(_) => Err(Error::Storage),
    }
}

fn save_state(root: &FsPath, org: Uuid, state: &VaultsStateView) -> Result<(), Error> {
    let path = store_path(root, org);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| Error::Storage)?;
    }
    let bytes = serde_json::to_vec_pretty(state).map_err(|_| Error::Storage)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| Error::Storage)?;
    std::fs::rename(&tmp, &path).map_err(|_| Error::Storage)?;
    Ok(())
}

fn slugify(name: &str) -> String {
    let s: String = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "vault".to_owned()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn resolve_vault_path(root: &FsPath, name: &str, raw_path: Option<&str>) -> Result<String, Error> {
    let candidate = raw_path.map(str::trim).filter(|s| !s.is_empty());
    match candidate {
        Some(p) => {
            if p.contains("..") || p.len() > 256 {
                return Err(Error::InvalidInput);
            }
            if p.starts_with("/data/") || p.starts_with("/hdd/") {
                Ok(p.to_owned())
            } else {
                let rel = p.trim_start_matches('/');
                let dir = root.join("vaults").join(rel);
                std::fs::create_dir_all(&dir).map_err(|_| Error::Storage)?;
                Ok(format!("/data/vaults/{rel}"))
            }
        }
        None => {
            let slug = slugify(name);
            let dir = root.join("vaults").join(&slug);
            std::fs::create_dir_all(&dir).map_err(|_| Error::Storage)?;
            Ok(format!("/data/vaults/{slug}"))
        }
    }
}

fn normalize_access_mode(mode: Option<&str>) -> Result<String, Error> {
    match mode.map(str::trim) {
        None | Some("") | Some("read_write") => Ok("read_write".to_owned()),
        Some("read_only") => Ok("read_only".to_owned()),
        _ => Err(Error::InvalidInput),
    }
}

#[utoipa::path(get,path="/v1/orgs/{org}/vaults",params(("org"=Uuid,Path)),responses((status=200,body=VaultsStateView),(status=401)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<VaultsStateView>, ApiError> {
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    let view = tokio::task::spawn_blocking(move || load_state(&root, org))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(Json(view))
}

#[utoipa::path(post,path="/v1/orgs/{org}/vaults",params(("org"=Uuid,Path)),request_body=CreateVaultRequest,responses((status=201,body=ObsidianVault),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<CreateVaultRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<ObsidianVault>), ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let name = body.name.trim().to_owned();
    if name.is_empty() || name.len() > 100 || body.description.len() > 500 {
        return Err(Error::InvalidInput.into());
    }
    let access_mode = normalize_access_mode(body.access_mode.as_deref())?;
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()
    })
    .await?;
    let vault = tokio::task::spawn_blocking(move || -> Result<ObsidianVault, Error> {
        let mut st = load_state(&root, org)?;
        let resolved_path = resolve_vault_path(&root, &name, body.path.as_deref())?;
        let vault = ObsidianVault {
            id: Uuid::new_v4(),
            name,
            path: resolved_path,
            description: body.description.trim().to_owned(),
            access_mode,
            assigned_agent_ids: body.assigned_agent_ids,
            assigned_department_ids: body.assigned_department_ids,
            created_at: now_unix(),
        };
        st.vaults.push(vault.clone());
        save_state(&root, org, &st)?;
        Ok(vault)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok((StatusCode::CREATED, Json(vault)))
}

#[utoipa::path(put,path="/v1/orgs/{org}/vaults/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),request_body=UpdateVaultRequest,responses((status=200,body=ObsidianVault),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn update(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<UpdateVaultRequest>, JsonRejection>,
) -> Result<Json<ObsidianVault>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()
    })
    .await?;
    let updated = tokio::task::spawn_blocking(move || -> Result<ObsidianVault, Error> {
        let mut st = load_state(&root, org)?;
        let item = st
            .vaults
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
        if let Some(mode) = body.access_mode {
            item.access_mode = normalize_access_mode(Some(&mode))?;
        }
        if let Some(agents) = body.assigned_agent_ids {
            item.assigned_agent_ids = agents;
        }
        if let Some(depts) = body.assigned_department_ids {
            item.assigned_department_ids = depts;
        }
        let cloned = item.clone();
        save_state(&root, org, &st)?;
        Ok(cloned)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(Json(updated))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/vaults/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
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
        let mut st = load_state(&root, org)?;
        let before = st.vaults.len();
        st.vaults.retain(|v| v.id != id);
        if st.vaults.len() == before {
            return Err(Error::NotFound);
        }
        save_state(&root, org, &st)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put,path="/v1/orgs/{org}/vaults/universal-skill",params(("org"=Uuid,Path)),request_body=SetUniversalSkillRequest,responses((status=200,body=UniversalObsidianSkill),(status=400),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn set_universal_skill(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<SetUniversalSkillRequest>, JsonRejection>,
) -> Result<Json<UniversalObsidianSkill>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let name = body.name.trim().to_owned();
    let filename = body.filename.trim().to_owned();
    if name.is_empty()
        || name.len() > 100
        || filename.is_empty()
        || filename.len() > 120
        || body.content.is_empty()
        || body.content.len() > MAX_SKILL_BYTES
    {
        return Err(Error::InvalidInput.into());
    }
    let root = state.store.root().to_path_buf();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.write()
    })
    .await?;
    let skill = tokio::task::spawn_blocking(move || -> Result<UniversalObsidianSkill, Error> {
        let mut st = load_state(&root, org)?;
        let skill = UniversalObsidianSkill {
            name,
            filename,
            content: body.content,
            updated_at: now_unix(),
        };
        st.universal_skill = Some(skill.clone());
        save_state(&root, org, &st)?;
        Ok(skill)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(Json(skill))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/vaults", get(list).post(create))
        .route(
            "/v1/orgs/{org}/vaults/universal-skill",
            put(set_universal_skill),
        )
        .route("/v1/orgs/{org}/vaults/{id}", put(update).delete(remove))
}
