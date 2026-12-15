//! Notification: the last stop, and the one that cannot be undone.
//!
//! A sent e-mail has no compensation, which is exactly why it is the last stop
//! on every itinerary. The slip's `undo` field is empty here, and that absence
//! is a design statement rather than an omission.

mod wording;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use platform::db::Db;
use platform::log::Logger;
use platform::slip::{Direction, Slip, Stop};
use platform::worker::Outcome;
use serde_json::json;
use std::sync::Arc;

#[derive(Clone)]
struct App {
    db: Db,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = platform::env_or("SERVICE_NAME", "notification-service");
    let logger = Arc::new(Logger::new(service.clone()));
    let database_url = platform::env_var("DATABASE_URL")?;
    let redis_url = platform::env_var("REDIS_URL")?;
    let port: u16 = platform::env_or("PORT", "9684").parse()?;

    let db = platform::db::connect(&database_url).await?;
    platform::db::apply_schema(&db, include_str!("../schema.sql")).await?;

    let worker_db = db.clone();
    let worker_logger = logger.clone();
    tokio::spawn(async move {
        let result = platform::worker::run(
            "notification".to_string(),
            redis_url,
            worker_logger,
            move |stop: Stop, slip: Slip| {
                let db = worker_db.clone();
                async move { handle(db, stop, slip).await }
            },
        )
        .await;
        if let Err(error) = result {
            tracing::error!(%error, "the notification worker stopped");
        }
    });

    let router = Router::new()
        .route("/health/live", get(|| async { platform::health::live() }))
        .route("/health/ready", get(|State(app): State<App>| async move {
            platform::health::ready(&app.db).await
        }))
        .route("/messages/:order_id", get(for_order))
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
        "send-confirmation" => send(&db, &slip).await,
        other => anyhow::bail!("notification was asked to {other}, which it does not do"),
    }
}

async fn send(db: &Db, slip: &Slip) -> anyhow::Result<Outcome> {
    // The slip says which way the story went, so this service does not have to
    // ask anybody what happened.
    let cancelled = slip.direction == Direction::Unwinding || slip.failure.is_some();
    let template = if cancelled { "ORDER_CANCELLED" } else { "ORDER_CONFIRMED" };
    let reference = slip
        .payload
        .get("reference")
        .and_then(|value| value.as_str())
        .unwrap_or("your order")
        .to_string();

    // Points, if the slip visited loyalty. If it did not, the sentence is
    // simply not written: this service does not know whether loyalty exists.
    let points = slip
        .visited
        .iter()
        .find(|visit| visit.operation == "award-points")
        .and_then(|visit| visit.detail.as_ref())
        .and_then(|detail| detail.get("points"))
        .and_then(|value| value.as_i64());

    let message = wording::compose(template, &reference, slip.failure.as_deref(), points);
    let message_id = uuid::Uuid::new_v4().to_string();

    let client = db.lock().await;
    let inserted = client
        .execute(
            "insert into messages (message_id, order_id, template, subject, body)
             values ($1, $2, $3, $4, $5)
             on conflict (order_id, template) do nothing",
            &[&message_id, &slip.order_id, &template, &message.subject, &message.body],
        )
        .await?;

    Ok(Outcome::Done {
        outcome: "SENT".into(),
        detail: Some(json!({
            "template": template,
            "points_mentioned": points,
            "repeat": inserted == 0,
        })),
        // Nothing here. An e-mail that has been sent cannot be unsent, which
        // is why this is the last stop on every route.
        undo: None,
    })
}

async fn for_order(State(app): State<App>, Path(order_id): Path<String>) -> impl IntoResponse {
    let client = app.db.lock().await;
    match client
        .query(
            "select template, subject, body, sent_at from messages
             where order_id = $1 order by sent_at",
            &[&order_id],
        )
        .await
    {
        Ok(rows) => (
            StatusCode::OK,
            Json(json!(rows
                .iter()
                .map(|row| {
                    let sent: chrono::DateTime<chrono::Utc> = row.get("sent_at");
                    json!({
                        "template": row.get::<_, String>("template"),
                        "subject": row.get::<_, String>("subject"),
                        "body": row.get::<_, String>("body"),
                        "sent_at": sent.to_rfc3339(),
                    })
                })
                .collect::<Vec<_>>())),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}
