//! The slip comes home.
//!
//! Whatever happened out there — confirmed, refused, or unwound back to
//! nothing — the slip returns on one stream carrying its own history. The
//! order is settled from the slip rather than from a running tally kept here,
//! which is why this service does not need to have been up while the checkout
//! was happening.

use crate::{store, App};
use platform::slip::{Direction, Slip};
use platform::stream;

pub async fn listen(app: App, redis_url: String) -> anyhow::Result<()> {
    let mut connection = stream::connect(&redis_url).await?;
    stream::ensure_group(&mut connection, stream::DONE_STREAM).await?;
    app.logger.event(
        "done.listening",
        serde_json::json!({ "stream": stream::DONE_STREAM }),
    );

    loop {
        let deliveries =
            match stream::receive(&mut connection, stream::DONE_STREAM, "order-1", 2000).await {
                Ok(deliveries) => deliveries,
                Err(error) => {
                    app.logger
                        .event("done.read_failed", serde_json::json!({ "detail": error.to_string() }));
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    continue;
                }
            };

        for delivery in deliveries {
            let slip: Slip = match serde_json::from_value(delivery.body.clone()) {
                Ok(slip) => slip,
                Err(error) => {
                    app.logger
                        .event("done.unreadable", serde_json::json!({ "detail": error.to_string() }));
                    let _ = stream::ack(&mut connection, stream::DONE_STREAM, &delivery.id).await;
                    continue;
                }
            };

            if let Err(error) = settle(&app, &slip, &mut connection).await {
                app.logger.about(
                    "ERROR",
                    "done.settle_failed",
                    Some(&slip.correlation_id),
                    Some(&slip.order_id),
                    Some(&slip.slip_id),
                    serde_json::json!({ "detail": error.to_string() }),
                );
                continue; // left unacknowledged, so it will be redelivered
            }
            let _ = stream::ack(&mut connection, stream::DONE_STREAM, &delivery.id).await;
        }
    }
}

async fn settle(
    app: &App,
    slip: &Slip,
    connection: &mut redis::aio::MultiplexedConnection,
) -> anyhow::Result<()> {
    store::record_slip(&app.db, slip).await?;

    let state = match slip.direction {
        Direction::Forward => "CONFIRMED",
        Direction::Unwinding => "CANCELLED",
    };
    store::settle(&app.db, &slip.order_id, state, slip.failure.as_deref()).await?;

    // One event, for anybody who wants it. Checkout does not wait for a reader.
    let event = serde_json::json!({
        "event_id": uuid::Uuid::new_v4().to_string(),
        "event_type": if state == "CONFIRMED" { "order.confirmed" } else { "order.cancelled" },
        "schema_version": 1,
        "occurred_at": platform::now().to_rfc3339(),
        "order_id": slip.order_id,
        "correlation_id": slip.correlation_id,
        "itinerary": slip.itinerary,
        "data": {
            "state": state,
            "stops": slip.visited.len(),
            "failure_reason": slip.failure,
            "route": slip.visited.iter().map(|v| v.operation.clone()).collect::<Vec<_>>(),
        }
    });
    stream::send(connection, stream::EVENT_STREAM, &event).await?;

    app.logger.about(
        "INFO",
        "order.settled",
        Some(&slip.correlation_id),
        Some(&slip.order_id),
        Some(&slip.slip_id),
        serde_json::json!({ "state": state, "stops": slip.visited.len() }),
    );
    Ok(())
}
