//! The HTTP surface. Checkout is one call, and it returns before the slip has
//! finished travelling: the customer gets an order number immediately and the
//! confirmation follows.

use crate::{catalogue, plans, store, App};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use platform::stream;
use serde::Deserialize;
use serde_json::json;

pub fn router(app: App) -> Router {
    Router::new()
        .route("/health/live", get(|| async { platform::health::live() }))
        .route("/health/ready", get(ready))
        .route("/orders", post(place).get(list))
        .route("/orders/:order_id", get(one))
        .route("/orders/:order_id/slip", get(slip))
        .route("/itineraries", get(itineraries))
        .route("/itineraries/active", post(choose))
        .route("/catalogue", get(products))
        .with_state(app)
}

async fn ready(State(app): State<App>) -> impl IntoResponse {
    platform::health::ready(&app.db).await
}

#[derive(Deserialize)]
struct Line {
    sku: String,
    quantity: i32,
}

#[derive(Deserialize)]
struct Basket {
    customer_id: String,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    partner_id: Option<String>,
    items: Vec<Line>,
}

async fn place(
    State(app): State<App>,
    headers: HeaderMap,
    Json(basket): Json<Basket>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-correlation-id")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let idempotency_key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string());

    // The same key twice is the same order, answered with the first reply.
    if let Some(key) = &idempotency_key {
        match store::replay(&app.db, key).await {
            Ok(Some(response)) => return (StatusCode::OK, Json(response)).into_response(),
            Ok(None) => {}
            Err(error) => return failure(error),
        }
    }

    if basket.items.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "a basket with nothing in it is not an order" })),
        )
            .into_response();
    }

    let mut lines = Vec::new();
    let mut total_cents: i64 = 0;
    for item in &basket.items {
        let Some(unit_cents) = catalogue::price(&item.sku) else {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": "unknown sku", "sku": item.sku })),
            )
                .into_response();
        };
        if item.quantity < 1 {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": "quantity must be at least 1", "sku": item.sku })),
            )
                .into_response();
        }
        total_cents += unit_cents * item.quantity as i64;
        lines.push((item.sku.clone(), item.quantity, unit_cents));
    }

    // Which route this order takes is read now, so an operator changing the
    // active template does not re-route orders already on their way.
    let chosen = match store::active(&app.db).await {
        Ok(Some((name, version))) => plans::key(&name, version as u32),
        Ok(None) => app.default_itinerary.clone(),
        Err(error) => return failure(error),
    };
    let Some(itinerary) = app.itineraries.get(&chosen) else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "the active itinerary is not loaded", "itinerary": chosen })),
        )
            .into_response();
    };

    let order_id = uuid::Uuid::new_v4().to_string();
    let reference = platform::reference();
    let new_order = store::NewOrder {
        order_id: order_id.clone(),
        reference: reference.clone(),
        customer_id: basket.customer_id.clone(),
        channel: basket.channel.clone().unwrap_or_else(|| "WEB".into()),
        partner_id: basket.partner_id.clone(),
        total_cents,
        itinerary: chosen.clone(),
        correlation_id: correlation_id.clone(),
        lines: lines.clone(),
    };
    if let Err(error) = store::insert_order(&app.db, &new_order).await {
        return failure(error);
    }

    let payload = json!({
        "order_id": order_id,
        "reference": reference,
        "customer_id": basket.customer_id,
        "channel": new_order.channel,
        "partner_id": basket.partner_id,
        "total_cents": total_cents,
        "lines": lines.iter().map(|(sku, quantity, unit_cents)| json!({
            "sku": sku, "quantity": quantity, "unit_cents": unit_cents,
        })).collect::<Vec<_>>(),
    });
    let slip = plans::slip_for(itinerary, &order_id, &correlation_id, payload);

    let first = match slip.next_service() {
        Some(service) => stream::stop_stream(&service),
        None => stream::DONE_STREAM.to_string(),
    };
    let document = match serde_json::to_value(&slip) {
        Ok(document) => document,
        Err(error) => return failure(error.into()),
    };
    {
        let mut connection = app.redis.lock().await;
        if let Err(error) = stream::send(&mut connection, &first, &document).await {
            return failure(error);
        }
    }

    app.logger.about(
        "INFO",
        "slip.issued",
        Some(&correlation_id),
        Some(&order_id),
        Some(&slip.slip_id),
        json!({ "itinerary": chosen, "stops": slip.remaining.len(), "first": first }),
    );

    let response = json!({
        "order_id": order_id,
        "reference": reference,
        "state": "ACCEPTED",
        "total_cents": total_cents,
        "itinerary": chosen,
        "slip_id": slip.slip_id,
        "correlation_id": correlation_id,
    });
    if let Some(key) = &idempotency_key {
        if let Err(error) = store::remember(&app.db, key, &order_id, &response).await {
            return failure(error);
        }
    }
    (StatusCode::CREATED, Json(response)).into_response()
}

async fn one(State(app): State<App>, Path(order_id): Path<String>) -> impl IntoResponse {
    match store::order(&app.db, &order_id).await {
        Ok(Some(order)) => (StatusCode::OK, Json(order)).into_response(),
        Ok(None) => not_found(),
        Err(error) => failure(error),
    }
}

async fn slip(State(app): State<App>, Path(order_id): Path<String>) -> impl IntoResponse {
    match store::slip_for_order(&app.db, &order_id).await {
        Ok(Some(document)) => (StatusCode::OK, Json(document)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "no slip has come back for this order yet" })),
        )
            .into_response(),
        Err(error) => failure(error),
    }
}

#[derive(Deserialize)]
struct Limit {
    #[serde(default)]
    limit: Option<i64>,
}

async fn list(State(app): State<App>, Query(limit): Query<Limit>) -> impl IntoResponse {
    match store::recent(&app.db, limit.limit.unwrap_or(20).clamp(1, 200)).await {
        Ok(orders) => (StatusCode::OK, Json(json!({ "orders": orders }))).into_response(),
        Err(error) => failure(error),
    }
}

/// Every route the platform knows, and which one new orders take. This is the
/// governance surface: a route is a document an operator can read.
async fn itineraries(State(app): State<App>) -> impl IntoResponse {
    let active = match store::active(&app.db).await {
        Ok(Some((name, version))) => plans::key(&name, version as u32),
        Ok(None) => app.default_itinerary.clone(),
        Err(error) => return failure(error),
    };
    let available = app
        .itineraries
        .values()
        .map(|itinerary| {
            json!({
                "itinerary": plans::key(&itinerary.name, itinerary.version),
                "description": itinerary.description,
                "stops": itinerary.stops.iter().map(|stop| json!({
                    "service": stop.service,
                    "operation": stop.operation,
                    "undo": stop.undo,
                })).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    (
        StatusCode::OK,
        Json(json!({ "active": active, "available": available })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct Choice {
    itinerary: String,
}

/// Changing the route a checkout takes. No service is redeployed, and no code
/// in this service mentions the services the new route visits.
async fn choose(State(app): State<App>, Json(choice): Json<Choice>) -> impl IntoResponse {
    let Some(itinerary) = app.itineraries.get(&choice.itinerary) else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "no such itinerary",
                "asked_for": choice.itinerary,
                "available": app.itineraries.keys().collect::<Vec<_>>(),
            })),
        )
            .into_response();
    };
    if let Err(error) = store::set_active(&app.db, &itinerary.name, itinerary.version as i32).await {
        return failure(error);
    }
    app.logger.event(
        "itinerary.changed",
        json!({ "active": choice.itinerary, "stops": itinerary.stops.len() }),
    );
    (
        StatusCode::OK,
        Json(json!({
            "active": choice.itinerary,
            "stops": itinerary.stops.iter().map(|stop| stop.operation.clone()).collect::<Vec<_>>(),
        })),
    )
        .into_response()
}

async fn products() -> impl IntoResponse {
    let items = catalogue::ITEMS
        .iter()
        .map(|item| {
            json!({
                "sku": item.sku,
                "description": item.description,
                "unit_cents": item.unit_cents,
            })
        })
        .collect::<Vec<_>>();
    (StatusCode::OK, Json(json!({ "catalogue": items })))
}

fn not_found() -> axum::response::Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" }))).into_response()
}

fn failure(error: anyhow::Error) -> axum::response::Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": "the order service could not complete this", "detail": error.to_string() })),
    )
        .into_response()
}
