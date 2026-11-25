//! Organization-local administrative department metadata; membership grants no authority.
use crate::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Department {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub revision: i64,
    pub members: Vec<Uuid>,
}
