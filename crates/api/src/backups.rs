//! Admin-only SQLite online backup routes under DATA_DIR.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use botbook_core::{Error, Uuid};
use serde::Serialize;
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BackupInfo {
    pub filename: String,
    pub size_bytes: u64,
    pub created_unix: u64,
}

fn backups_dir(root: &std::path::Path, org: Uuid) -> PathBuf {
    root.join("organizations")
        .join(org.to_string())
        .join("backups")
}

#[utoipa::path(get,path="/v1/orgs/{org}/backups",params(("org"=Uuid,Path)),responses((status=200,body=Vec<BackupInfo>),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn list(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<BackupInfo>>, ApiError> {
    let store = state.store.clone();
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.admin()
    })
    .await?;
    let dir = backups_dir(store.root(), org);
    let items = tokio::task::spawn_blocking(move || -> botbook_core::Result<Vec<BackupInfo>> {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(Error::Storage),
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".sqlite") {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                let created_unix = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                out.push(BackupInfo {
                    filename: name,
                    size_bytes: meta.len(),
                    created_unix,
                });
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.created_unix));
        out.truncate(50);
        Ok(out)
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(Json(items))
}

#[utoipa::path(post,path="/v1/orgs/{org}/backups",params(("org"=Uuid,Path)),responses((status=201,body=BackupInfo),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
pub(super) async fn create(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<BackupInfo>), ApiError> {
    let store = state.store.clone();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let filename = format!("backup-{now_ms}.sqlite");
    let dest_dir = backups_dir(store.root(), org);
    let dest = dest_dir.join(&filename);
    let fname_for_db = filename.clone();

    let info = db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_online_backup(&actor, &fname_for_db)?;
        std::fs::create_dir_all(&dest_dir).map_err(|_| Error::Storage)?;
        db.backup(&dest)?;
        let meta = std::fs::metadata(&dest).map_err(|_| Error::Storage)?;
        Ok(BackupInfo {
            filename: fname_for_db,
            size_bytes: meta.len(),
            created_unix: (now_ms / 1000) as u64,
        })
    })
    .await?;

    Ok((StatusCode::CREATED, Json(info)))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new().route("/v1/orgs/{org}/backups", get(list).post(create))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::Secret;
    use botbook_store::Store;
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn online_backups_require_admin_and_create_valid_sqlite_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "BackupOrg",
                "owner",
                &Secret::new("backup test pass".into()),
            )
            .unwrap();
        let app = crate::router(store);
        let path = format!("/v1/orgs/{org}/backups");

        let unauth = app
            .clone()
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        let created = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        let created_json: Value =
            serde_json::from_slice(&to_bytes(created.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert!(created_json["size_bytes"].as_u64().unwrap() > 0);

        let listed = app
            .oneshot(
                Request::builder()
                    .uri(&path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let list_json: Value =
            serde_json::from_slice(&to_bytes(listed.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(list_json.as_array().unwrap().len(), 1);
    }
}
