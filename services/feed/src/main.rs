//! The event feed: the read path the AI recommendation feature needs.
//!
//! It is a separate consumer group on the event stream, so it gets its own copy
//! of every event and its own position in the log. If the data team's model is
//! down for a day it catches up afterwards, and nothing on the checkout path
//! ever waited for it.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use platform::db::Db;
use platform::log::Logger;
use platform::stream;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Clone)]
struct App {
    db: Db,
    max_page: i64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = platform::env_or("SERVICE_NAME", "feed-service");
    let logger = Arc::new(Logger::new(service.clone()));
    let database_url = platform::env_var("DATABASE_URL")?;
    let redis_url = platform::env_var("REDIS_URL")?;
    let port: u16 = platform::env_or("PORT", "9685").parse()?;
    let max_page: i64 = platform::env_or("MAX_PAGE", "500").parse()?;

    let db = platform::db::connect(&database_url).await?;
    platform::db::apply_schema(&db, include_str!("../schema.sql")).await?;

    let consumer_db = db.clone();
    let consumer_logger = logger.clone();
    tokio::spawn(async move {
        if let Err(error) = consume(consumer_db, redis_url, consumer_logger).await {
            tracing::error!(%error, "the feed consumer stopped");
        }
    });

    let router = Router::new()
        .route("/health/live", get(|| async { platform::health::live() }))
        .route("/health/ready", get(|State(app): State<App>| async move {
            platform::health::ready(&app.db).await
        }))
        .route("/events", get(page))
        .route("/stats", get(stats))
        .with_state(App { db, max_page });

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    logger.event("service.listening", json!({ "port": port }));
    axum::serve(listener, router)
        .with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; })
        .await?;
    Ok(())
}

async fn consume(db: Db, redis_url: String, logger: Arc<Logger>) -> anyhow::Result<()> {
    let mut connection = stream::connect(&redis_url).await?;
    stream::ensure_group(&mut connection, stream::EVENT_STREAM).await?;
    logger.event("feed.listening", json!({ "stream": stream::EVENT_STREAM }));

    loop {
        let deliveries =
            match stream::receive(&mut connection, stream::EVENT_STREAM, "feed-1", 2000).await {
                Ok(deliveries) => deliveries,
                Err(error) => {
                    logger.event("feed.read_failed", json!({ "detail": error.to_string() }));
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    continue;
                }
            };

        for delivery in deliveries {
            match store(&db, &delivery.body).await {
                Ok(()) => {}
                Err(error) => {
                    // An event that cannot be stored is set aside rather than
                    // retried forever, because one bad document must not stop
                    // the feed for everybody.
                    let client = db.lock().await;
                    let _ = client
                        .execute(
                            "insert into quarantine (raw, reason) values ($1, $2)",
                            &[&delivery.body.to_string(), &error.to_string()],
                        )
                        .await;
                    drop(client);
                    logger.event("event.quarantined", json!({ "detail": error.to_string() }));
                }
            }
            let _ = stream::ack(&mut connection, stream::EVENT_STREAM, &delivery.id).await;
        }
    }
}

async fn store(db: &Db, body: &serde_json::Value) -> anyhow::Result<()> {
    let event_id = body
        .get("event_id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("the event carried no event_id"))?
        .to_string();
    let event_type = body
        .get("event_type")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("the event carried no event_type"))?
        .to_string();
    let occurred_at = body
        .get("occurred_at")
        .and_then(|value| value.as_str())
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|value| value.with_timezone(&chrono::Utc))
        .ok_or_else(|| anyhow::anyhow!("the event carried no readable occurred_at"))?;
    let order_id = body.get("order_id").and_then(|value| value.as_str()).map(String::from);
    let correlation_id = body
        .get("correlation_id")
        .and_then(|value| value.as_str())
        .map(String::from);

    let client = db.lock().await;
    client
        .execute(
            "insert into events (event_id, event_type, order_id, correlation_id,
                                 occurred_at, document)
             values ($1, $2, $3, $4, $5, $6)
             on conflict (event_id) do nothing",
            &[&event_id, &event_type, &order_id, &correlation_id, &occurred_at, body],
        )
        .await?;
    Ok(())
}

#[derive(Deserialize)]
struct Cursor {
    #[serde(default)]
    after: Option<i64>,
    #[serde(default)]
    limit: Option<i64>,
}

/// The cursor the model resumes from. It asks for everything after the last
/// sequence number it saw, which means a model rebuilt from scratch can replay
/// the whole history without anybody re-publishing anything.
async fn page(State(app): State<App>, Query(cursor): Query<Cursor>) -> impl IntoResponse {
    let after = cursor.after.unwrap_or(0);
    let limit = cursor.limit.unwrap_or(100).clamp(1, app.max_page);
    let client = app.db.lock().await;
    match client
        .query(
            "select seq, event_id, event_type, order_id, correlation_id,
                    occurred_at, document
             from events where seq > $1 order by seq limit $2",
            &[&after, &limit],
        )
        .await
    {
        Ok(rows) => {
            let next = rows.last().map(|row| row.get::<_, i64>("seq")).unwrap_or(after);
            let events = rows
                .iter()
                .map(|row| {
                    let occurred: chrono::DateTime<chrono::Utc> = row.get("occurred_at");
                    json!({
                        "seq": row.get::<_, i64>("seq"),
                        "event_id": row.get::<_, String>("event_id"),
                        "event_type": row.get::<_, String>("event_type"),
                        "order_id": row.get::<_, Option<String>>("order_id"),
                        "correlation_id": row.get::<_, Option<String>>("correlation_id"),
                        "occurred_at": occurred.to_rfc3339(),
                        "event": row.get::<_, serde_json::Value>("document"),
                    })
                })
                .collect::<Vec<_>>();
            (
                StatusCode::OK,
                Json(json!({ "count": events.len(), "next_after": next, "events": events })),
            )
                .into_response()
        }
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}

async fn stats(State(app): State<App>) -> impl IntoResponse {
    let client = app.db.lock().await;
    let totals = client
        .query_one(
            "select count(*)::bigint as events,
                    coalesce(max(seq), 0)::bigint as newest
             from events",
            &[],
        )
        .await;
    let quarantined = client
        .query_one("select count(*)::bigint as n from quarantine", &[])
        .await;
    let by_type = client
        .query(
            "select event_type, count(*)::bigint as n from events
             group by event_type order by event_type",
            &[],
        )
        .await;

    match (totals, quarantined, by_type) {
        (Ok(totals), Ok(quarantined), Ok(by_type)) => {
            let mut counts = serde_json::Map::new();
            for row in &by_type {
                counts.insert(
                    row.get::<_, String>("event_type"),
                    json!(row.get::<_, i64>("n")),
                );
            }
            (
                StatusCode::OK,
                Json(json!({
                    "events": totals.get::<_, i64>("events"),
                    "quarantined": quarantined.get::<_, i64>("n"),
                    "newest_seq": totals.get::<_, i64>("newest"),
                    "by_type": counts,
                })),
            )
                .into_response()
        }
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "could not read the feed's own tables" })),
        )
            .into_response(),
    }
}
