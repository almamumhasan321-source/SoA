//! Postgres, one connection per service.
//!
//! A single connection rather than a pool is a deliberate simplification of the
//! prototype and is named as one in Section 6.3. It is enough to demonstrate
//! that each service owns its own schema and can reach nothing else, which is
//! the property this section is about.

use anyhow::Context;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls};

pub type Db = Arc<Mutex<Client>>;

/// Connects, retrying while Postgres finishes starting. A container that gives
/// up after one refused connection makes `docker compose up` a lottery.
pub async fn connect(url: &str) -> anyhow::Result<Db> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        match tokio_postgres::connect(url, NoTls).await {
            Ok((client, connection)) => {
                tokio::spawn(async move {
                    if let Err(error) = connection.await {
                        tracing::error!(%error, "the database connection closed");
                    }
                });
                return Ok(Arc::new(Mutex::new(client)));
            }
            Err(error) => {
                if std::time::Instant::now() > deadline {
                    return Err(error).context("database never became available");
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
    }
}

/// Applies this service's schema at boot. The statements are written to be safe
/// to run again, so a restart is not a special case.
pub async fn apply_schema(db: &Db, sql: &str) -> anyhow::Result<()> {
    let client = db.lock().await;
    client.batch_execute(sql).await.context("applying the schema")?;
    Ok(())
}
