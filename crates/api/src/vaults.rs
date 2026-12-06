//! Universal Obsidian Vaults + Universal Obsidian Skill (persisted strictly under DATA_DIR).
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
use std::{
    path::Path as FsPath,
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

fn resolve_vault_path(
    root: &FsPath,
    org: Uuid,
    name: &str,
    raw_path: Option<&str>,
) -> Result<String, Error> {
    use std::path::Component;
    let base = root
        .join("organizations")
        .join(org.to_string())
        .join("vaults");
    let candidate = raw_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| slugify(name));
    if candidate.len() > 256 {
        return Err(Error::InvalidInput);
    }
    let supplied = FsPath::new(&candidate);
    let relative = if supplied.is_absolute() {
        supplied
            .strip_prefix(&base)
            .map_err(|_| Error::InvalidInput)?
    } else {
        supplied
    };
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(Error::InvalidInput);
    }
    // Reject an existing symlink at every component before creating organization-local directories.
    let mut path = root.to_path_buf();
    for component in [
        "organizations".to_owned(),
        org.to_string(),
        "vaults".to_owned(),
    ]
    .into_iter()
    .chain(
        relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    ) {
        path.push(component);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if !meta.is_dir() || meta.file_type().is_symlink() => {
                return Err(Error::InvalidInput);
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&path).map_err(|_| Error::Storage)?;
            }
            Err(_) => return Err(Error::Storage),
        }
    }
    path.to_str().map(str::to_owned).ok_or(Error::InvalidInput)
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
    let view = db(state.store, org, bearer(&headers)?, |db, actor| {
        db.ui_document::<VaultsStateView>(&actor, UiDocument::Vaults)
    })
    .await?;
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
    let vault = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(&actor, UiDocument::Vaults, |st: &mut VaultsStateView| {
            let resolved_path = resolve_vault_path(&root, org, &name, body.path.as_deref())?;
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
            Ok(vault)
        })
    })
    .await?;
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
    let updated = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(&actor, UiDocument::Vaults, |st: &mut VaultsStateView| {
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
            Ok(cloned)
        })
    })
    .await?;
    Ok(Json(updated))
}

#[utoipa::path(delete,path="/v1/orgs/{org}/vaults/{id}",params(("org"=Uuid,Path),("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
pub(super) async fn remove(
    State(state): State<ApiState>,
    Path((org, id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(&actor, UiDocument::Vaults, |st: &mut VaultsStateView| {
            let before = st.vaults.len();
            st.vaults.retain(|v| v.id != id);
            if st.vaults.len() == before {
                return Err(Error::NotFound);
            }
            Ok(())
        })
    })
    .await?;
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
    let skill = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.update_ui_document(&actor, UiDocument::Vaults, |st: &mut VaultsStateView| {
            let skill = UniversalObsidianSkill {
                name,
                filename,
                content: body.content,
                updated_at: now_unix(),
            };
            st.universal_skill = Some(skill.clone());
            Ok(skill)
        })
    })
    .await?;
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
        // Escaped JSON for 256 KiB of content is larger than the global 40 KiB cap.
        .layer(DefaultBodyLimit::max(1536 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vault_paths_follow_data_dir_and_are_organization_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let a = resolve_vault_path(dir.path(), first, "Notes", None).unwrap();
        let b = resolve_vault_path(dir.path(), second, "Notes", None).unwrap();
        assert_ne!(a, b);
        assert!(FsPath::new(&a).starts_with(dir.path()));
        for path in [
            "../other",
            "/hdd/notes",
            "/data/vaults/notes",
            "safe/../../escape",
        ] {
            assert!(resolve_vault_path(dir.path(), first, "Notes", Some(path)).is_err());
        }
        #[cfg(unix)]
        {
            let link = dir
                .path()
                .join("organizations")
                .join(first.to_string())
                .join("vaults/link");
            std::os::unix::fs::symlink(dir.path(), &link).unwrap();
            assert!(resolve_vault_path(dir.path(), first, "Notes", Some("link/escape")).is_err());
            assert!(!dir.path().join("escape").exists());
        }
    }
}
