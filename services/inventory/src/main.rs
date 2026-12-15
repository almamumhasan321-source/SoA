//! Inventory: it holds stock and it gives stock back.
//!
//! It is handed a slip, it reads the one stop addressed to it, and it answers.
//! It does not know what comes next, and it does not know what came before.

mod stock;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use platform::log::Logger;
use platform::slip::{Slip, Stop};
use platform::worker::Outcome;
use serde_json::json;
use std::sync::Arc;

#[derive(Clone)]
struct App {
    db: platform::db::Db,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = platform::env_or("SERVICE_NAME", "inventory-service");
    let logger = Arc::new(Logger::new(service.clone()));
    let database_url = platform::env_var("DATABASE_URL")?;
    let redis_url = platform::env_var("REDIS_URL")?;
    let port: u16 = platform::env_or("PORT", "9681").parse()?;

    let db = platform::db::connect(&database_url).await?;
    platform::db::apply_schema(&db, include_str!("../schema.sql")).await?;

    // The stop name on the slip is the whole of this service's interface.
    let worker_db = db.clone();
    let worker_logger = logger.clone();
    tokio::spawn(async move {
        let result = platform::worker::run(
            "inventory".to_string(),
            redis_url,
            worker_logger,
            move |stop: Stop, slip: Slip| {
                let db = worker_db.clone();
                async move { handle(db, stop, slip).await }
            },
        )
        .await;
        if let Err(error) = result {
            tracing::error!(%error, "the inventory worker stopped");
        }
    });

    let router = Router::new()
        .route("/health/live", get(|| async { platform::health::live() }))
        .route("/health/ready", get(|State(app): State<App>| async move {
            platform::health::ready(&app.db).await
        }))
        .route("/stock", get(all_stock))
        .route("/holds/:order_id", get(one_hold))
        .with_state(App { db });

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    logger.event("service.listening", json!({ "port": port }));
    axum::serve(listener, router)
        .with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; })
        .await?;
    Ok(())
}

async fn handle(db: platform::db::Db, stop: Stop, slip: Slip) -> anyhow::Result<Outcome> {
    match stop.operation.as_str() {
        "reserve-stock" => stock::reserve(&db, &slip).await,
        "release-stock" => stock::release(&db, &slip.order_id).await,
        other => anyhow::bail!("inventory was asked to {other}, which it does not do"),
    }
}

async fn all_stock(State(app): State<App>) -> impl IntoResponse {
    match stock::all(&app.db).await {
        Ok(rows) => (StatusCode::OK, Json(rows)).into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}

async fn one_hold(State(app): State<App>, Path(order_id): Path<String>) -> impl IntoResponse {
    match stock::hold(&app.db, &order_id).await {
        Ok(Some(hold)) => (StatusCode::OK, Json(hold)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "no hold for that order" })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}
