//! The order service: it writes the slip and it reads the slip back.
//!
//! What it does not do is run the checkout. It has no idea that an inventory
//! service or a payment service exists; it loads a template, copies the stops
//! onto a slip, and posts the slip to whichever stream the first stop names.
//! Some time later the slip comes back on the done stream with its whole
//! history written on it, and the order is settled from that.

mod catalogue;
mod done;
mod plans;
mod routes;
mod store;

use platform::log::Logger;
use platform::slip::Itinerary;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct App {
    pub db: platform::db::Db,
    pub redis: Arc<Mutex<redis::aio::MultiplexedConnection>>,
    pub logger: Arc<Logger>,
    pub itineraries: Arc<BTreeMap<String, Itinerary>>,
    pub default_itinerary: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = platform::env_or("SERVICE_NAME", "order-service");
    let logger = Arc::new(Logger::new(service.clone()));

    let database_url = platform::env_var("DATABASE_URL")?;
    let redis_url = platform::env_var("REDIS_URL")?;
    let port: u16 = platform::env_or("PORT", "9680").parse()?;
    let directory = platform::env_or("ITINERARY_DIR", "/app/itineraries");
    let default_itinerary = platform::env_or("DEFAULT_ITINERARY", "checkout.v2");

    let db = platform::db::connect(&database_url).await?;
    platform::db::apply_schema(&db, include_str!("../schema.sql")).await?;

    let itineraries = plans::load(&directory)?;
    if !itineraries.contains_key(&default_itinerary) {
        anyhow::bail!("{default_itinerary} is not one of the itineraries in {directory}");
    }
    logger.event(
        "itineraries.loaded",
        serde_json::json!({
            "directory": directory,
            "available": itineraries.keys().collect::<Vec<_>>(),
            "default": default_itinerary,
        }),
    );

    // The active template survives a restart, so an operator's change is not
    // quietly undone by a deployment.
    if store::active(&db).await?.is_none() {
        let itinerary = &itineraries[&default_itinerary];
        store::set_active(&db, &itinerary.name, itinerary.version as i32).await?;
    }

    let redis = platform::stream::connect(&redis_url).await?;
    let app = App {
        db: db.clone(),
        redis: Arc::new(Mutex::new(redis)),
        logger: logger.clone(),
        itineraries: Arc::new(itineraries),
        default_itinerary,
    };

    // The slip comes home on its own stream, which this service is the only
    // consumer of.
    let background = app.clone();
    let url = redis_url.clone();
    tokio::spawn(async move {
        if let Err(error) = done::listen(background, url).await {
            tracing::error!(%error, "the done listener stopped");
        }
    });

    let router = routes::router(app);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    logger.event("service.listening", serde_json::json!({ "port": port }));
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// A rolling release must not cut a request off mid-flight.
async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
}
