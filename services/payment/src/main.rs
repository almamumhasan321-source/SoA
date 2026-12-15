//! Payment: it authorises, and it voids what it authorised.

mod decision;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use decision::{decide, Decision};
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
    let service = platform::env_or("SERVICE_NAME", "payment-service");
    let logger = Arc::new(Logger::new(service.clone()));
    let database_url = platform::env_var("DATABASE_URL")?;
    let redis_url = platform::env_var("REDIS_URL")?;
    let port: u16 = platform::env_or("PORT", "9682").parse()?;

    let db = platform::db::connect(&database_url).await?;
    platform::db::apply_schema(&db, include_str!("../schema.sql")).await?;

    let worker_db = db.clone();
    let worker_logger = logger.clone();
    tokio::spawn(async move {
        let result = platform::worker::run(
            "payment".to_string(),
            redis_url,
            worker_logger,
            move |stop: Stop, slip: Slip| {
                let db = worker_db.clone();
                async move { handle(db, stop, slip).await }
            },
        )
        .await;
        if let Err(error) = result {
            tracing::error!(%error, "the payment worker stopped");
        }
    });

    let router = Router::new()
        .route("/health/live", get(|| async { platform::health::live() }))
        .route("/health/ready", get(|State(app): State<App>| async move {
            platform::health::ready(&app.db).await
        }))
        .route("/authorisations/:order_id", get(one))
        .route("/policy", get(policy))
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
        "authorise-payment" => authorise(&db, &slip).await,
        "void-authorisation" => void(&db, &slip.order_id).await,
        other => anyhow::bail!("payment was asked to {other}, which it does not do"),
    }
}

async fn authorise(db: &Db, slip: &Slip) -> anyhow::Result<Outcome> {
    let order_id = slip.order_id.clone();
    let amount_cents = slip
        .payload
        .get("total_cents")
        .and_then(|value| value.as_i64())
        .ok_or_else(|| anyhow::anyhow!("the slip carried no total"))?;
    let customer_id = slip
        .payload
        .get("customer_id")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();

    let client = db.lock().await;
    // One authorisation per order, whoever asks and however often.
    if let Some(row) = client
        .query_opt(
            "select state, psp_reference, reason from authorisations where order_id = $1",
            &[&order_id],
        )
        .await?
    {
        let state: String = row.get("state");
        return Ok(if state == "AUTHORISED" {
            Outcome::Done {
                outcome: "AUTHORISED".into(),
                detail: Some(json!({
                    "psp_reference": row.get::<_, Option<String>>("psp_reference"),
                    "amount_cents": amount_cents,
                    "repeat": true,
                })),
                undo: Some("void-authorisation".into()),
            }
        } else {
            Outcome::Refused {
                reason: row
                    .get::<_, Option<String>>("reason")
                    .unwrap_or_else(|| "the card was not authorised".into()),
                detail: Some(json!({ "state": state })),
            }
        });
    }

    match decide(&customer_id, amount_cents) {
        Decision::Authorised => {
            let psp_reference = format!("PSP-G-{}", &uuid::Uuid::new_v4().to_string()[..8].to_uppercase());
            client
                .execute(
                    "insert into authorisations (order_id, state, amount_cents, psp_reference)
                     values ($1, 'AUTHORISED', $2, $3)",
                    &[&order_id, &amount_cents, &psp_reference],
                )
                .await?;
            Ok(Outcome::Done {
                outcome: "AUTHORISED".into(),
                detail: Some(json!({
                    "psp_reference": psp_reference,
                    "amount_cents": amount_cents,
                })),
                undo: Some("void-authorisation".into()),
            })
        }
        Decision::Declined(reason) => {
            client
                .execute(
                    "insert into authorisations (order_id, state, amount_cents, reason)
                     values ($1, 'DECLINED', $2, $3)",
                    &[&order_id, &amount_cents, &reason],
                )
                .await?;
            Ok(Outcome::Refused {
                reason,
                detail: Some(json!({ "amount_cents": amount_cents })),
            })
        }
    }
}

async fn void(db: &Db, order_id: &str) -> anyhow::Result<Outcome> {
    let client = db.lock().await;
    let updated = client
        .execute(
            "update authorisations set state = 'VOIDED', voided_at = now()
             where order_id = $1 and state = 'AUTHORISED'",
            &[&order_id],
        )
        .await?;
    Ok(Outcome::Undone {
        outcome: if updated == 1 { "VOIDED".into() } else { "NOTHING_TO_VOID".into() },
        detail: Some(json!({ "order_id": order_id })),
    })
}

async fn one(State(app): State<App>, Path(order_id): Path<String>) -> impl IntoResponse {
    let client = app.db.lock().await;
    match client
        .query_opt(
            "select state, amount_cents, psp_reference, reason from authorisations
             where order_id = $1",
            &[&order_id],
        )
        .await
    {
        Ok(Some(row)) => (
            StatusCode::OK,
            Json(json!({
                "order_id": order_id,
                "state": row.get::<_, String>("state"),
                "amount_cents": row.get::<_, i64>("amount_cents"),
                "psp_reference": row.get::<_, Option<String>>("psp_reference"),
                "reason": row.get::<_, Option<String>>("reason"),
            })),
        )
            .into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "no authorisation for that order" })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.to_string() })),
        )
            .into_response(),
    }
}

async fn policy() -> impl IntoResponse {
    Json(json!({
        "ceiling_cents": decision::CEILING_CENTS,
        "note": "no card number reaches this service; the provider holds the card",
    }))
}
