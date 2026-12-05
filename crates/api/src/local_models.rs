//! Admin-controlled, opt-in local model lifecycle routes (install, start, stop/unload on demand).
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use botbook_core::{
    Error, Uuid,
    endpoint::{LocalModelsStatus, find_local_model_preset},
};
use botbook_drivers::local_models;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PullProgressView {
    pub model_tag: String,
    pub pulling: bool,
    pub percent: u8,
    pub status: String,
    pub completed_mb: u64,
    pub total_mb: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SystemMetricsView {
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: u8,
    pub cpu_cores: u16,
    pub cpu_load_1m: f32,
    pub cpu_freq_ghz: Option<f32>,
    pub cpu_percent: Option<u8>,
    pub temp_c: Option<f32>,
    pub vram_used_gb: Option<f32>,
    pub vram_total_gb: Option<f32>,
    pub ollama_gpu_active: bool,
    pub ollama_gpu_mode: String,
    pub limits_status: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OllamaRuntimeStatusView {
    pub state: String,
    pub progress_percent: u8,
    pub message: String,
    pub logs: String,
    pub gpu_detected: bool,
    pub gpu_vendor: String,
    pub gpu_summary: String,
    pub metrics: SystemMetricsView,
    pub pulls: Vec<PullProgressView>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PullCustomModelRequest {
    pub model: String,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartRuntimeRequest {
    #[serde(default)]
    pub use_gpu: bool,
    #[serde(default)]
    pub gpu_vendor: Option<String>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/local-models/status",params(("org"=Uuid,Path)),responses((status=200,body=LocalModelsStatus),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn status(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<LocalModelsStatus>, ApiError> {
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    Ok(Json(local_models::status().await))
}

#[utoipa::path(post,path="/v1/orgs/{org}/local-models/{preset}/install",params(("org"=Uuid,Path),("preset"=String,Path)),responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=503)),security(("bearer"=[])))]
pub(super) async fn install(
    State(state): State<ApiState>,
    Path((org, preset_id)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let preset = find_local_model_preset(&preset_id).ok_or(Error::NotFound)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_local_model_action(&actor, preset.id, "local_model.install")
    })
    .await?;
    local_models::install(preset).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post,path="/v1/orgs/{org}/local-models/{preset}/start",params(("org"=Uuid,Path),("preset"=String,Path)),responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=503)),security(("bearer"=[])))]
pub(super) async fn start(
    State(state): State<ApiState>,
    Path((org, preset_id)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let preset = find_local_model_preset(&preset_id).ok_or(Error::NotFound)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_local_model_action(&actor, preset.id, "local_model.start")
    })
    .await?;
    local_models::start(preset).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post,path="/v1/orgs/{org}/local-models/{preset}/stop",params(("org"=Uuid,Path),("preset"=String,Path)),responses((status=204),(status=400),(status=401),(status=403),(status=404),(status=503)),security(("bearer"=[])))]
pub(super) async fn stop(
    State(state): State<ApiState>,
    Path((org, preset_id)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let preset = find_local_model_preset(&preset_id).ok_or(Error::NotFound)?;
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_local_model_action(&actor, preset.id, "local_model.stop")
    })
    .await?;
    local_models::stop(preset).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get,path="/v1/orgs/{org}/local-models/runtime",params(("org"=Uuid,Path)),responses((status=200,body=OllamaRuntimeStatusView),(status=401),(status=403)),security(("bearer"=[])))]
pub(super) async fn runtime_status(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<OllamaRuntimeStatusView>, ApiError> {
    db(state.store, org, bearer(&headers)?, |_, actor| {
        actor.read(false)
    })
    .await?;
    let st = tokio::task::spawn_blocking(local_models::runtime_status)
        .await
        .map_err(|_| Error::DriverUnavailable)?;
    let pulls = local_models::active_pulls()
        .into_iter()
        .map(|p| PullProgressView {
            model_tag: p.model_tag,
            pulling: p.pulling,
            percent: p.percent,
            status: p.status,
            completed_mb: p.completed_mb,
            total_mb: p.total_mb,
            error: p.error,
        })
        .collect();
    Ok(Json(OllamaRuntimeStatusView {
        state: st.state,
        progress_percent: st.progress_percent,
        message: st.message,
        logs: st.logs,
        gpu_detected: st.gpu_detected,
        gpu_vendor: st.gpu_vendor,
        gpu_summary: st.gpu_summary,
        metrics: SystemMetricsView {
            ram_used_gb: st.metrics.ram_used_gb,
            ram_total_gb: st.metrics.ram_total_gb,
            ram_percent: st.metrics.ram_percent,
            cpu_cores: st.metrics.cpu_cores,
            cpu_load_1m: st.metrics.cpu_load_1m,
            cpu_freq_ghz: st.metrics.cpu_freq_ghz,
            cpu_percent: st.metrics.cpu_percent,
            temp_c: st.metrics.temp_c,
            vram_used_gb: st.metrics.vram_used_gb,
            vram_total_gb: st.metrics.vram_total_gb,
            ollama_gpu_active: st.metrics.ollama_gpu_active,
            ollama_gpu_mode: st.metrics.ollama_gpu_mode,
            limits_status: st.metrics.limits_status,
        },
        pulls,
    }))
}

#[utoipa::path(post,path="/v1/orgs/{org}/local-models/pull",params(("org"=Uuid,Path)),request_body=PullCustomModelRequest,responses((status=204),(status=400),(status=401),(status=403),(status=503)),security(("bearer"=[])))]
pub(super) async fn pull_custom(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<PullCustomModelRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    let model_tag = body.model.trim().to_owned();
    let audit_id: String = model_tag.chars().take(64).collect();
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_local_model_action(&actor, &audit_id, "local_model.install")
    })
    .await?;
    local_models::pull_custom(&model_tag).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post,path="/v1/orgs/{org}/local-models/runtime/start",params(("org"=Uuid,Path)),request_body=StartRuntimeRequest,responses((status=204),(status=400),(status=401),(status=403),(status=503)),security(("bearer"=[])))]
pub(super) async fn runtime_start(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    // Only a missing body means the defaults; an unreadable one is the caller's mistake.
    let req: StartRuntimeRequest = if body.is_empty() {
        StartRuntimeRequest::default()
    } else {
        serde_json::from_slice(&body).map_err(|_| Error::InvalidInput)?
    };
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_local_model_action(&actor, "ollama-runtime", "local_model.runtime_start")
    })
    .await?;
    let vendor = req.gpu_vendor.unwrap_or_else(|| "nvidia".to_owned());
    tokio::task::spawn_blocking(move || local_models::start_runtime(req.use_gpu, &vendor))
        .await
        .map_err(|_| Error::DriverUnavailable)??;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post,path="/v1/orgs/{org}/local-models/runtime/stop",params(("org"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=503)),security(("bearer"=[])))]
pub(super) async fn runtime_stop(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    db(state.store, org, bearer(&headers)?, move |db, actor| {
        db.record_local_model_action(&actor, "ollama-runtime", "local_model.runtime_stop")
    })
    .await?;
    tokio::task::spawn_blocking(local_models::stop_runtime)
        .await
        .map_err(|_| Error::DriverUnavailable)??;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/orgs/{org}/local-models/status", get(status))
        .route("/v1/orgs/{org}/local-models/runtime", get(runtime_status))
        .route("/v1/orgs/{org}/local-models/pull", post(pull_custom))
        .route(
            "/v1/orgs/{org}/local-models/runtime/start",
            post(runtime_start),
        )
        .route(
            "/v1/orgs/{org}/local-models/runtime/stop",
            post(runtime_stop),
        )
        .route(
            "/v1/orgs/{org}/local-models/{preset}/install",
            post(install),
        )
        .route("/v1/orgs/{org}/local-models/{preset}/start", post(start))
        .route("/v1/orgs/{org}/local-models/{preset}/stop", post(stop))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn runtime_start_rejects_a_body_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap(
                "LocalMod",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let app = crate::router(store);
        for body in ["{", r#"{"use_gpus":true}"#] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(format!("/v1/orgs/{org}/local-models/runtime/start"))
                        .header("authorization", format!("Bearer {}", token.expose()))
                        .header("content-type", "application/json")
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        }
    }

    #[tokio::test]
    async fn local_models_are_default_off_admin_gated_and_reject_unknown_presets() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap(
                "LocalMod",
                "owner",
                &Secret::new("owner test password".into()),
            )
            .unwrap();
        let mut db = store.open(org).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let reader_token = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader test password".into()),
                Role::Reader,
                Scope::Write,
            )
            .unwrap();
        let app = crate::router(store);

        let status_path = format!("/v1/orgs/{org}/local-models/status");
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&status_path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        let ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&status_path)
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_slice(&to_bytes(ok.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert_eq!(body["enabled"], false);
        assert_eq!(body["models"].as_array().unwrap().len(), 2);

        let forbidden = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!(
                        "/v1/orgs/{org}/local-models/qwen3-coder-30b-a3b-q5_k_m/start"
                    ))
                    .header("authorization", format!("Bearer {}", reader_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let unknown = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/orgs/{org}/local-models/not-a-preset/install"))
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unknown.status(), StatusCode::NOT_FOUND);

        let disabled = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!(
                        "/v1/orgs/{org}/local-models/qwen3-coder-30b-a3b-q5_k_m/start"
                    ))
                    .header("authorization", format!("Bearer {}", owner_token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(disabled.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
