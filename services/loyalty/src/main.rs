//! Loyalty: it awards points, and it takes them back.
//!
//! This service is the version's demonstration. It was written and deployed
//! while checkout was already running, and it joined checkout the moment an
//! operator made `checkout.v3` the active itinerary. No other service was
//! changed, rebuilt or restarted for that to happen.

mod points;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use platform::db::Db;
use platform::log::Logger;
use platform::slip::{Slip, Stop};
use platform::worker::Outcome;
use serde_json::json;
use std::sync::Arc;

#[derive(Clone)]
struct App {
    db: Db,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = platform::env_or("SERVICE_NAME", "loyalty-service");
    let logger = Arc::new(Logger::new(service.clone()));
    let database_url = platform::env_var("DATABASE_URL")?;
    let redis_url = platform::env_var("REDIS_URL")?;
    let port: u16 = platform::env_or("PORT", "9683").parse()?;

    let db = platform::db::connect(&database_url).await?;
    platform::db::apply_schema(&db, include_str!("../schema.sql")).await?;

    let worker_db = db.clone();
    let worker_logger = logger.clone();
    tokio::spawn(async move {
        let result = platform::worker::run(
            "loyalty".to_string(),
            redis_url,
            worker_logger,
            move |stop: Stop, slip: Slip| {
                let db = worker_db.clone();
                async move { handle(db, stop, slip).await }
            },
        )
        .await;
        if let Err(error) = result {
            tracing::error!(%error, "the loyalty worker stopped");
        }
    });

    let router = Router::new()
        .route("/health/live", get(|| async { platform::health::live() }))
        .route("/health/ready", get(|State(app): State<App>| async move {
            platform::health::ready(&app.db).await
        }))
        .route("/points/:order_id", get(for_order))
        .route("/customers/:customer_id/points", get(for_customer))
        .with_state(App { db });

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    logger.event("service.listening", json!({ "port": port }));
    axum::serve(listener, router)
        .with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; })
        .await?;
    Ok(())
}

async fn handle(db: Db, stop: Stop, slip: Slip) -> anyhow::Result<Outcome> {
    match stop.operation.as_str() {
        "award-points" => award(&db, &stop, &slip).await,
        "revoke-points" => revoke(&db, &slip.order_id).await,
        other => anyhow::bail!("loyalty was asked to {other}, which it does not do"),
    }
}

async fn award(db: &Db, stop: &Stop, slip: &Slip) -> anyhow::Result<Outcome> {
    let order_id = slip.order_id.clone();
    let total_cents = slip
        .payload
        .get("total_cents")
        .and_then(|value| value.as_i64())
        .ok_or_else(|| anyhow::anyhow!("the slip carried no total"))?;
    let customer_id = slip
        .payload
        .get("customer_id")
        .and_then(|value| value.as_str())
        .unwrap_or("unknown")
        .to_string();

    // The rate the itinerary fixed for this stop, not a constant in this code.
    let per_euro = stop
        .settings
        .get("points_per_euro")
        .and_then(|value| value.as_i64())
        .unwrap_or(points::DEFAULT_PER_EURO);
    let earned = points::earned(total_cents, per_euro);

    let client = db.lock().await;
    let inserted = client
        .execute(
            "insert into ledger (order_id, customer_id, points, state)
             values ($1, $2, $3, 'AWARDED') on conflict (order_id) do nothing",
            &[&order_id, &customer_id, &earned],
        )
        .await?;

    Ok(Outcome::Done {
        outcome: "AWARDED".into(),
        detail: Some(json!({
            "points": earned,
            "points_per_euro": per_euro,
            "repeat": inserted == 0,
        })),
        undo: Some("revoke-points".into()),
    })
}

async fn revoke(db: &Db, order_id: &str) -> anyhow::Result<Outcome> {
    let client = db.lock().await;
    let updated = client
        .execute(
            "update ledger set state = 'REVOKED', points = 0, revoked_at = now()
             where order_id = $1 and state = 'AWARDED'",
            &[&order_id],
        )
        .await?;
    Ok(Outcome::Undone {
        outcome: if updated == 1 { "REVOKED".into() } else { "NOTHING_TO_REVOKE".into() },
        detail: Some(json!({ "order_id": order_id })),
    })
}

async fn for_order(State(app): State<App>, Path(order_id): Path<String>) -> impl IntoResponse {
    let client = app.db.lock().await;
    match client
        .query_opt(
            "select customer_id, points, state from ledger where order_id = $1",
            &[&order_id],
        )
        .await
    {
        Ok(Some(row)) => (
            StatusCode::OK,
            Json(json!({
                "order_id": order_id,
                "customer_id": row.get::<_, String>("customer_id"),
                "points": row.get::<_, i32>("points"),
                "state": row.get::<_, String>("state"),
            })),
        )
            .into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "no points for that order" })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}

async fn for_customer(State(app): State<App>, Path(customer_id): Path<String>) -> impl IntoResponse {
    let client = app.db.lock().await;
    match client
        .query_one(
            "select coalesce(sum(points), 0)::bigint as total,
                    count(*) filter (where state = 'AWARDED')::bigint as orders
             from ledger where customer_id = $1",
            &[&customer_id],
        )
        .await
    {
        Ok(row) => (
            StatusCode::OK,
            Json(json!({
                "customer_id": customer_id,
                "points": row.get::<_, i64>("total"),
                "orders": row.get::<_, i64>("orders"),
            })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}
