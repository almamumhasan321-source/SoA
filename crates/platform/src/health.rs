//! Liveness and readiness, which are different questions.
//!
//! `/health/live` touches nothing: if the process is running it answers, so a
//! database blip does not get the container killed and restarted into the same
//! blip. `/health/ready` asks the database whether it is there, so an instance
//! that cannot serve is taken out of rotation without being destroyed.

use axum::http::StatusCode;
use axum::Json;

pub fn live() -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::OK, Json(serde_json::json!({ "status": "live" })))
}

pub async fn ready(db: &crate::db::Db) -> (StatusCode, Json<serde_json::Value>) {
    let client = db.lock().await;
    match client.simple_query("select 1").await {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "status": "ready" }))),
        Err(error) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "status": "not_ready", "detail": error.to_string() })),
        ),
    }
}
