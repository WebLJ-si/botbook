//! Admin-managed fixed schemas and bounded collection reads for task results.
use super::{ApiError, ApiState, bearer, db};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::HeaderMap,
    routing::get,
};
use botbook_core::{
    AgentResultSchemaAssignment, Error, ResultDocument, ResultSchema, ResultSchemaDefinition, Uuid,
};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetSchema {
    definition: ResultSchemaDefinition,
    expected_revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetAgentSchemas {
    schema_ids: Vec<Uuid>,
    expected_revision: i64,
}

#[derive(Deserialize)]
struct PageQuery {
    after: Option<String>,
    limit: Option<usize>,
}

#[utoipa::path(get,path="/v1/orgs/{org}/result-schemas",params(("org"=Uuid,Path)),responses((status=200,body=[ResultSchema]),(status=401),(status=403)),security(("bearer"=[])))]
async fn list_schemas(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<ResultSchema>>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, |db, actor| {
            db.result_schemas(&actor)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/result-schemas",params(("org"=Uuid,Path)),request_body=SetSchema,responses((status=200,body=ResultSchema),(status=400),(status=401),(status=403),(status=409)),security(("bearer"=[])))]
async fn set_schema(
    State(state): State<ApiState>,
    Path(org): Path<Uuid>,
    headers: HeaderMap,
    body: Result<Json<SetSchema>, JsonRejection>,
) -> Result<Json<ResultSchema>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_result_schema(&actor, body.definition, body.expected_revision)
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/agents/{agent}/result-schemas",params(("org"=Uuid,Path),("agent"=Uuid,Path)),responses((status=200,body=AgentResultSchemaAssignment),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn agent_schemas(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<AgentResultSchemaAssignment>, ApiError> {
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.agent_result_schema_assignment(&actor, agent)
        })
        .await?,
    ))
}

#[utoipa::path(put,path="/v1/orgs/{org}/agents/{agent}/result-schemas",params(("org"=Uuid,Path),("agent"=Uuid,Path)),request_body=SetAgentSchemas,responses((status=200,body=AgentResultSchemaAssignment),(status=400),(status=401),(status=403),(status=404),(status=409)),security(("bearer"=[])))]
async fn set_agent_schemas(
    State(state): State<ApiState>,
    Path((org, agent)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    body: Result<Json<SetAgentSchemas>, JsonRejection>,
) -> Result<Json<AgentResultSchemaAssignment>, ApiError> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.set_agent_result_schema_assignment(
                &actor,
                agent,
                &body.schema_ids,
                body.expected_revision,
            )
        })
        .await?,
    ))
}

#[utoipa::path(get,path="/v1/orgs/{org}/collections/{collection}/records",params(("org"=Uuid,Path),("collection"=String,Path),("after"=Option<String>,Query),("limit"=Option<usize>,Query)),responses((status=200,body=[ResultDocument]),(status=400),(status=401),(status=403),(status=404)),security(("bearer"=[])))]
async fn records(
    State(state): State<ApiState>,
    Path((org, collection)): Path<(Uuid, String)>,
    query: Result<Query<PageQuery>, QueryRejection>,
    headers: HeaderMap,
) -> Result<Json<Vec<ResultDocument>>, ApiError> {
    let Query(query) = query.map_err(|_| Error::InvalidInput)?;
    let limit = query.limit.unwrap_or(100);
    let after = query.after;
    Ok(Json(
        db(state.store, org, bearer(&headers)?, move |db, actor| {
            db.result_documents(&actor, &collection, after.as_deref(), limit)
        })
        .await?,
    ))
}

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/orgs/{org}/result-schemas",
            get(list_schemas).put(set_schema),
        )
        .route(
            "/v1/orgs/{org}/agents/{agent}/result-schemas",
            get(agent_schemas).put(set_agent_schemas),
        )
        .route(
            "/v1/orgs/{org}/collections/{collection}/records",
            get(records),
        )
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use botbook_core::{Role, Scope, Secret};
    use botbook_store::Store;
    use serde_json::json;
    use tower::ServiceExt;

    #[tokio::test]
    async fn result_schema_routes_require_admin_and_bound_collection_reads() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, owner_token) = store
            .bootstrap("Test", "owner", &Secret::new("owner password".into()))
            .unwrap();
        let mut database = store.open(org).unwrap();
        let owner = database.authenticate(&owner_token).unwrap();
        let agent_id = database.agents(&owner).unwrap()[0].id;
        let reader_token = database
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let runtime = std::sync::Arc::new(botbook_drivers::runtime::CliRuntime::disabled());
        let app = crate::router_with_runtime(store, runtime);
        assert!(
            crate::openapi()["paths"]
                .get("/v1/orgs/{org}/result-schemas")
                .is_some()
        );
        assert!(
            crate::openapi()["paths"]
                .get("/v1/orgs/{org}/agents/{agent}/result-schemas")
                .is_some()
        );
        let openapi = crate::openapi();
        let record_parameters = openapi["paths"]["/v1/orgs/{org}/collections/{collection}/records"]
            ["get"]["parameters"]
            .as_array()
            .unwrap();
        assert!(
            record_parameters
                .iter()
                .any(|parameter| parameter["name"] == "after")
        );
        assert!(
            record_parameters
                .iter()
                .any(|parameter| parameter["name"] == "limit")
        );

        let body = json!({
            "definition": {
                "collection": "inventory",
                "natural_key_field": "sku",
                "fields": [
                    {"name":"sku","field_type":"string","required":true},
                    {"name":"quantity","field_type":"integer","required":true}
                ]
            },
            "expected_revision": 0
        });
        let request = Request::builder()
            .method("PUT")
            .uri(format!("/v1/orgs/{org}/result-schemas"))
            .header("authorization", format!("Bearer {}", owner_token.expose()))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let value: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(value["revision"], 1);
        let schema_id = value["id"].as_str().unwrap();
        let assignment_body = json!({
            "schema_ids": [schema_id],
            "expected_revision": 0
        });
        let assignment_path = format!("/v1/orgs/{org}/agents/{agent_id}/result-schemas");
        let request = Request::builder()
            .method("PUT")
            .uri(&assignment_path)
            .header("authorization", format!("Bearer {}", owner_token.expose()))
            .header("content-type", "application/json")
            .body(Body::from(assignment_body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let assignment: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(assignment["revision"], 1);
        assert_eq!(assignment["schema_ids"][0], schema_id);

        let request = Request::builder()
            .uri(&assignment_path)
            .header("authorization", format!("Bearer {}", owner_token.expose()))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let reread: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(reread, assignment);

        let request = Request::builder()
            .uri(&assignment_path)
            .header("authorization", format!("Bearer {}", reader_token.expose()))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let request = Request::builder()
            .method("PUT")
            .uri(&assignment_path)
            .header("authorization", format!("Bearer {}", reader_token.expose()))
            .header("content-type", "application/json")
            .body(Body::from(assignment_body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let request = Request::builder()
            .uri(format!(
                "/v1/orgs/{org}/collections/inventory/records?limit=1"
            ))
            .header("authorization", format!("Bearer {}", owner_token.expose()))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let records: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(records, json!([]));

        let request = Request::builder()
            .method("PUT")
            .uri(format!("/v1/orgs/{org}/result-schemas"))
            .header("authorization", format!("Bearer {}", reader_token.expose()))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let request = Request::builder()
            .uri(format!(
                "/v1/orgs/{org}/collections/inventory/records?limit=101"
            ))
            .header("authorization", format!("Bearer {}", owner_token.expose()))
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
