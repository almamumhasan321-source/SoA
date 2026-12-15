//! The part of a service that reads slips and forwards them.
//!
//! Every service in this platform runs exactly this loop. What differs between
//! them is the closure they pass in, which is the one thing the service
//! actually does. Nothing here knows what a reservation or an authorisation
//! is, and nothing here knows which service comes next: that is on the slip.

use crate::log::Logger;
use crate::slip::{Direction, Slip, Stop, Visit};
use crate::stream;
use std::future::Future;
use std::sync::Arc;

/// What a service reports after being asked to make its stop.
pub enum Outcome {
    /// It did the work. `undo` names the operation that would reverse it, and
    /// `None` means this stop cannot be taken back.
    Done {
        outcome: String,
        detail: Option<serde_json::Value>,
        undo: Option<String>,
    },
    /// It will not do the work, and the slip should turn around. This is a
    /// normal business answer — a declined card — not an error.
    Refused {
        reason: String,
        detail: Option<serde_json::Value>,
    },
    /// A debt has been paid back.
    Undone {
        outcome: String,
        detail: Option<serde_json::Value>,
    },
}

const ATTEMPTS: u32 = 3;

/// Reads this service's stream forever, handing each slip to `handler`.
pub async fn run<F, Fut>(
    service: String,
    redis_url: String,
    logger: Arc<Logger>,
    handler: F,
) -> anyhow::Result<()>
where
    F: Fn(Stop, Slip) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = anyhow::Result<Outcome>> + Send,
{
    let inbox = stream::stop_stream(&service);
    let mut connection = stream::connect(&redis_url).await?;
    stream::ensure_group(&mut connection, &inbox).await?;
    let consumer = format!("{service}-1");

    // Anything a previous instance took and never finished is claimed back, so
    // a slip cannot be stranded by a container that died mid-stop.
    let reclaimed: redis::RedisResult<redis::Value> = redis::cmd("XAUTOCLAIM")
        .arg(&inbox)
        .arg(stream::GROUP)
        .arg(&consumer)
        .arg(30_000i64)
        .arg("0-0")
        .query_async(&mut connection)
        .await;
    if reclaimed.is_err() {
        logger.event("reclaim.skipped", serde_json::json!({ "stream": inbox }));
    }

    logger.event(
        "worker.listening",
        serde_json::json!({ "stream": inbox, "consumer": consumer }),
    );

    loop {
        let deliveries = match stream::receive(&mut connection, &inbox, &consumer, 2000).await {
            Ok(deliveries) => deliveries,
            Err(error) => {
                logger.event("stream.read_failed", serde_json::json!({ "detail": error.to_string() }));
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                continue;
            }
        };

        for delivery in deliveries {
            let mut slip: Slip = match serde_json::from_value(delivery.body.clone()) {
                Ok(slip) => slip,
                Err(error) => {
                    logger.event(
                        "slip.unreadable",
                        serde_json::json!({ "id": delivery.id, "detail": error.to_string() }),
                    );
                    let _ = stream::ack(&mut connection, &inbox, &delivery.id).await;
                    continue;
                }
            };

            let Some(stop) = slip.current() else {
                logger.event("slip.no_stop", serde_json::json!({ "slip_id": slip.slip_id }));
                let _ = stream::ack(&mut connection, &inbox, &delivery.id).await;
                continue;
            };

            // A bounded retry, because a stop that fails because the database
            // blinked should not become a cancelled order.
            let mut result = handler(stop.clone(), slip.clone()).await;
            for attempt in 1..ATTEMPTS {
                if result.is_ok() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(150 * 2u64.pow(attempt))).await;
                result = handler(stop.clone(), slip.clone()).await;
            }

            let direction = slip.direction;
            match result {
                Ok(Outcome::Done { outcome, detail, undo }) => {
                    let visit = Visit {
                        service: service.clone(),
                        operation: stop.operation.clone(),
                        outcome,
                        at: crate::now(),
                        detail,
                    };
                    slip.advance(visit, undo);
                }
                Ok(Outcome::Refused { reason, detail }) => {
                    let visit = Visit {
                        service: service.clone(),
                        operation: stop.operation.clone(),
                        outcome: "REFUSED".into(),
                        at: crate::now(),
                        detail,
                    };
                    slip.turn_around(visit, reason);
                }
                Ok(Outcome::Undone { outcome, detail }) => {
                    let visit = Visit {
                        service: service.clone(),
                        operation: stop.operation.clone(),
                        outcome,
                        at: crate::now(),
                        detail,
                    };
                    slip.settle(visit);
                }
                Err(error) => {
                    // Three attempts failed. Rather than leave a customer with
                    // an order that is neither placed nor refused, the slip
                    // turns around and gives back whatever it already took.
                    let visit = Visit {
                        service: service.clone(),
                        operation: stop.operation.clone(),
                        outcome: "FAILED".into(),
                        at: crate::now(),
                        detail: Some(serde_json::json!({ "detail": error.to_string() })),
                    };
                    if direction == Direction::Forward {
                        slip.turn_around(visit, format!("{service} could not complete its stop"));
                    } else {
                        // A compensation that will not run is the one failure
                        // this design cannot resolve by itself.
                        logger.about(
                            "ERROR",
                            "compensation.stuck",
                            Some(&slip.correlation_id),
                            Some(&slip.order_id),
                            Some(&slip.slip_id),
                            serde_json::json!({ "operation": stop.operation, "detail": error.to_string() }),
                        );
                        slip.settle(visit);
                    }
                }
            }

            let target = slip
                .next_service()
                .map(|next| stream::stop_stream(&next))
                .unwrap_or_else(|| stream::DONE_STREAM.to_string());

            match serde_json::to_value(&slip) {
                Ok(body) => {
                    if let Err(error) = stream::send(&mut connection, &target, &body).await {
                        logger.event("slip.forward_failed", serde_json::json!({ "detail": error.to_string() }));
                        continue; // not acknowledged: it stays pending
                    }
                }
                Err(error) => {
                    logger.event("slip.unserialisable", serde_json::json!({ "detail": error.to_string() }));
                    continue;
                }
            }

            logger.about(
                "INFO",
                "slip.forwarded",
                Some(&slip.correlation_id),
                Some(&slip.order_id),
                Some(&slip.slip_id),
                serde_json::json!({ "operation": stop.operation, "to": target }),
            );
            let _ = stream::ack(&mut connection, &inbox, &delivery.id).await;
        }
    }
}
