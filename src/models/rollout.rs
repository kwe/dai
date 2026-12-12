use laravel::{model::model, time::Timestamp};
use serde_json::Value;

#[model]
pub struct Rollout {
    pub id: i64,
    pub operator_id: i64,
    pub state: String,
    pub plan: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Dispatch {
    pub id: i64,
    pub app_id: i64,
    pub repo: String,
    pub actor: String,
    pub state: String,
    pub rollout_id: Option<i64>,
    pub run_id: Option<i64>,
    pub replaces: Option<i64>,
    pub options: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
