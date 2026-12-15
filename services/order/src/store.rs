//! Everything this service does to its own database.

use platform::db::Db;
use platform::slip::Slip;
use serde_json::json;

pub struct NewOrder {
    pub order_id: String,
    pub reference: String,
    pub customer_id: String,
    pub channel: String,
    pub partner_id: Option<String>,
    pub total_cents: i64,
    pub itinerary: String,
    pub correlation_id: String,
    pub lines: Vec<(String, i32, i64)>,
}

pub async fn insert_order(db: &Db, order: &NewOrder) -> anyhow::Result<()> {
    let mut client = db.lock().await;
    let transaction = client.transaction().await?;
    transaction
        .execute(
            "insert into orders (order_id, reference, customer_id, channel, partner_id,
                                 state, total_cents, itinerary, correlation_id)
             values ($1, $2, $3, $4, $5, 'ACCEPTED', $6, $7, $8)",
            &[
                &order.order_id,
                &order.reference,
                &order.customer_id,
                &order.channel,
                &order.partner_id,
                &order.total_cents,
                &order.itinerary,
                &order.correlation_id,
            ],
        )
        .await?;
    for (sku, quantity, unit_cents) in &order.lines {
        transaction
            .execute(
                "insert into order_lines (order_id, sku, quantity, unit_cents)
                 values ($1, $2, $3, $4)",
                &[&order.order_id, sku, quantity, unit_cents],
            )
            .await?;
    }
    transaction.commit().await?;
    Ok(())
}

pub async fn settle(
    db: &Db,
    order_id: &str,
    state: &str,
    failure_reason: Option<&str>,
) -> anyhow::Result<()> {
    let client = db.lock().await;
    client
        .execute(
            "update orders set state = $2, failure_reason = $3, settled_at = now()
             where order_id = $1",
            &[&order_id, &state, &failure_reason],
        )
        .await?;
    Ok(())
}

pub async fn record_slip(db: &Db, slip: &Slip) -> anyhow::Result<()> {
    let document = serde_json::to_value(slip)?;
    let client = db.lock().await;
    client
        .execute(
            "insert into slips (slip_id, order_id, document) values ($1, $2, $3)
             on conflict (slip_id) do update set document = excluded.document,
                                                 received_at = now()",
            &[&slip.slip_id, &slip.order_id, &document],
        )
        .await?;
    Ok(())
}

pub async fn order(db: &Db, order_id: &str) -> anyhow::Result<Option<serde_json::Value>> {
    let client = db.lock().await;
    let Some(row) = client
        .query_opt(
            "select order_id, reference, customer_id, channel, partner_id, state,
                    total_cents, itinerary, correlation_id, failure_reason, created_at
             from orders where order_id = $1",
            &[&order_id],
        )
        .await?
    else {
        return Ok(None);
    };
    let lines = client
        .query(
            "select sku, quantity, unit_cents from order_lines
             where order_id = $1 order by sku",
            &[&order_id],
        )
        .await?;
    let created: chrono::DateTime<chrono::Utc> = row.get("created_at");
    Ok(Some(json!({
        "order_id": row.get::<_, String>("order_id"),
        "reference": row.get::<_, String>("reference"),
        "customer_id": row.get::<_, String>("customer_id"),
        "channel": row.get::<_, String>("channel"),
        "partner_id": row.get::<_, Option<String>>("partner_id"),
        "state": row.get::<_, String>("state"),
        "total_cents": row.get::<_, i64>("total_cents"),
        "itinerary": row.get::<_, String>("itinerary"),
        "correlation_id": row.get::<_, String>("correlation_id"),
        "failure_reason": row.get::<_, Option<String>>("failure_reason"),
        "created_at": created.to_rfc3339(),
        "lines": lines.iter().map(|line| json!({
            "sku": line.get::<_, String>("sku"),
            "quantity": line.get::<_, i32>("quantity"),
            "unit_cents": line.get::<_, i64>("unit_cents"),
        })).collect::<Vec<_>>(),
    })))
}

pub async fn slip_for_order(db: &Db, order_id: &str) -> anyhow::Result<Option<serde_json::Value>> {
    let client = db.lock().await;
    let row = client
        .query_opt(
            "select document from slips where order_id = $1
             order by received_at desc limit 1",
            &[&order_id],
        )
        .await?;
    Ok(row.map(|row| row.get::<_, serde_json::Value>("document")))
}

pub async fn recent(db: &Db, limit: i64) -> anyhow::Result<Vec<serde_json::Value>> {
    let client = db.lock().await;
    let rows = client
        .query(
            "select order_id, reference, state, total_cents, itinerary
             from orders order by created_at desc limit $1",
            &[&limit],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|row| {
            json!({
                "order_id": row.get::<_, String>("order_id"),
                "reference": row.get::<_, String>("reference"),
                "state": row.get::<_, String>("state"),
                "total_cents": row.get::<_, i64>("total_cents"),
                "itinerary": row.get::<_, String>("itinerary"),
            })
        })
        .collect())
}

pub async fn remember(
    db: &Db,
    key: &str,
    order_id: &str,
    response: &serde_json::Value,
) -> anyhow::Result<()> {
    let client = db.lock().await;
    client
        .execute(
            "insert into processed_request (key, order_id, response)
             values ($1, $2, $3) on conflict (key) do nothing",
            &[&key, &order_id, response],
        )
        .await?;
    Ok(())
}

pub async fn replay(db: &Db, key: &str) -> anyhow::Result<Option<serde_json::Value>> {
    let client = db.lock().await;
    let row = client
        .query_opt("select response from processed_request where key = $1", &[&key])
        .await?;
    Ok(row.map(|row| row.get::<_, serde_json::Value>("response")))
}

pub async fn set_active(db: &Db, name: &str, version: i32) -> anyhow::Result<()> {
    let client = db.lock().await;
    client
        .execute(
            "insert into active_itinerary (only_one, name, version)
             values (true, $1, $2)
             on conflict (only_one) do update set name = excluded.name,
                                                  version = excluded.version,
                                                  changed_at = now()",
            &[&name, &version],
        )
        .await?;
    Ok(())
}

pub async fn active(db: &Db) -> anyhow::Result<Option<(String, i32)>> {
    let client = db.lock().await;
    let row = client
        .query_opt("select name, version from active_itinerary where only_one", &[])
        .await?;
    Ok(row.map(|row| (row.get::<_, String>("name"), row.get::<_, i32>("version"))))
}
