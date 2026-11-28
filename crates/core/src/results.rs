//! Versioned, fixed-field schemas for structured task results.
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Primitive field types supported by the first result-schema version.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResultFieldType {
    String,
    Integer,
    Number,
    Boolean,
}

/// One declared field in a collection's immutable-after-first-write schema.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultFieldDefinition {
    pub name: String,
    pub field_type: ResultFieldType,
    pub required: bool,
}

/// Admin-supplied schema definition. Collection and field names are data labels,
/// never SQL identifiers. Only the declared primitive fields are accepted.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultSchemaDefinition {
    pub collection: String,
    pub natural_key_field: String,
    pub fields: Vec<ResultFieldDefinition>,
}

/// Persisted schema with an optimistic revision.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultSchema {
    pub id: Uuid,
    pub definition: ResultSchemaDefinition,
    pub revision: i64,
}

/// Administrator-managed schemas enabled for one organization-local agent.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentResultSchemaAssignment {
    pub agent_id: Uuid,
    pub schema_ids: Vec<Uuid>,
    pub revision: i64,
}

/// Current collection document; each task's submitted result is retained separately.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultDocument {
    pub collection: String,
    pub natural_key: String,
    pub task_id: Uuid,
    pub value: serde_json::Value,
    pub revision: u64,
    pub updated_at: i64,
}
