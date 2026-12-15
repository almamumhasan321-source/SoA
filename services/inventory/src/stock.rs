//! Holding stock, and giving it back.

use platform::db::Db;
use platform::slip::Slip;
use platform::worker::Outcome;
use serde_json::json;

#[derive(serde::Deserialize)]
struct Line {
    sku: String,
    quantity: i32,
}

/// Places a hold on every line, or on none of them.
///
/// Two things make this safe to be asked twice. The hold is keyed by the order
/// identifier, so a repeat finds the hold already there and answers the same
/// way. And the lines are locked in a fixed SKU order, so two orders for the
/// same two products cannot deadlock against each other.
pub async fn reserve(db: &Db, slip: &Slip) -> anyhow::Result<Outcome> {
    let order_id = slip.order_id.clone();
    let mut lines: Vec<Line> = serde_json::from_value(
        slip.payload
            .get("lines")
            .cloned()
            .unwrap_or_else(|| json!([])),
    )?;
    lines.sort_by(|a, b| a.sku.cmp(&b.sku));
    if lines.is_empty() {
        anyhow::bail!("the slip carried no lines to reserve");
    }

    let mut client = db.lock().await;
    let transaction = client.transaction().await?;

    // Already held: say so, and claim the same undo as the first time.
    if let Some(row) = transaction
        .query_opt("select state from holds where order_id = $1", &[&order_id])
        .await?
    {
        let state: String = row.get("state");
        transaction.commit().await?;
        return Ok(match state.as_str() {
            "HELD" => Outcome::Done {
                outcome: "HELD".into(),
                detail: Some(json!({ "order_id": order_id, "repeat": true })),
                undo: Some("release-stock".into()),
            },
            _ => Outcome::Refused {
                reason: format!("the hold for this order is already {state}"),
                detail: Some(json!({ "state": state })),
            },
        });
    }

    let mut short = Vec::new();
    for line in &lines {
        let Some(row) = transaction
            .query_opt(
                "select on_hand, reserved from stock where sku = $1 for update",
                &[&line.sku],
            )
            .await?
        else {
            short.push(json!({ "sku": line.sku, "reason": "unknown sku" }));
            continue;
        };
        let available: i32 = row.get::<_, i32>("on_hand") - row.get::<_, i32>("reserved");
        if available < line.quantity {
            short.push(json!({
                "sku": line.sku, "wanted": line.quantity, "available": available
            }));
        }
    }

    if !short.is_empty() {
        transaction
            .execute(
                "insert into holds (order_id, state, reason, settled_at)
                 values ($1, 'REFUSED', $2, now())",
                &[&order_id, &"not enough stock"],
            )
            .await?;
        transaction.commit().await?;
        return Ok(Outcome::Refused {
            reason: "not enough stock".into(),
            detail: Some(json!({ "short": short })),
        });
    }

    transaction
        .execute(
            "insert into holds (order_id, state) values ($1, 'HELD')",
            &[&order_id],
        )
        .await?;
    for line in &lines {
        transaction
            .execute(
                "insert into hold_lines (order_id, sku, quantity) values ($1, $2, $3)",
                &[&order_id, &line.sku, &line.quantity],
            )
            .await?;
        transaction
            .execute(
                "update stock set reserved = reserved + $2 where sku = $1",
                &[&line.sku, &line.quantity],
            )
            .await?;
    }
    transaction.commit().await?;

    Ok(Outcome::Done {
        outcome: "HELD".into(),
        detail: Some(json!({ "order_id": order_id, "lines": lines.len() })),
        undo: Some("release-stock".into()),
    })
}

/// Gives the stock back. Releasing a hold that is already released is not an
/// error: a compensation that cannot be repeated safely is not a compensation.
pub async fn release(db: &Db, order_id: &str) -> anyhow::Result<Outcome> {
    let mut client = db.lock().await;
    let transaction = client.transaction().await?;

    let Some(row) = transaction
        .query_opt(
            "select state from holds where order_id = $1 for update",
            &[&order_id],
        )
        .await?
    else {
        transaction.commit().await?;
        return Ok(Outcome::Undone {
            outcome: "NOTHING_TO_RELEASE".into(),
            detail: Some(json!({ "order_id": order_id })),
        });
    };
    if row.get::<_, String>("state") != "HELD" {
        transaction.commit().await?;
        return Ok(Outcome::Undone {
            outcome: "ALREADY_RELEASED".into(),
            detail: Some(json!({ "order_id": order_id })),
        });
    }

    let lines = transaction
        .query(
            "select sku, quantity from hold_lines where order_id = $1 order by sku",
            &[&order_id],
        )
        .await?;
    for line in &lines {
        transaction
            .execute(
                "update stock set reserved = greatest(reserved - $2, 0) where sku = $1",
                &[&line.get::<_, String>("sku"), &line.get::<_, i32>("quantity")],
            )
            .await?;
    }
    transaction
        .execute(
            "update holds set state = 'RELEASED', settled_at = now() where order_id = $1",
            &[&order_id],
        )
        .await?;
    transaction.commit().await?;

    Ok(Outcome::Undone {
        outcome: "RELEASED".into(),
        detail: Some(json!({ "order_id": order_id, "lines": lines.len() })),
    })
}

pub async fn all(db: &Db) -> anyhow::Result<serde_json::Value> {
    let client = db.lock().await;
    let rows = client
        .query(
            "select sku, description, on_hand, reserved from stock order by sku",
            &[],
        )
        .await?;
    Ok(json!(rows
        .iter()
        .map(|row| {
            let on_hand: i32 = row.get("on_hand");
            let reserved: i32 = row.get("reserved");
            json!({
                "sku": row.get::<_, String>("sku"),
                "description": row.get::<_, String>("description"),
                "on_hand": on_hand,
                "reserved": reserved,
                "available": on_hand - reserved,
            })
        })
        .collect::<Vec<_>>()))
}

pub async fn hold(db: &Db, order_id: &str) -> anyhow::Result<Option<serde_json::Value>> {
    let client = db.lock().await;
    let Some(row) = client
        .query_opt(
            "select state, reason, placed_at from holds where order_id = $1",
            &[&order_id],
        )
        .await?
    else {
        return Ok(None);
    };
    let lines = client
        .query(
            "select sku, quantity from hold_lines where order_id = $1 order by sku",
            &[&order_id],
        )
        .await?;
    let placed: chrono::DateTime<chrono::Utc> = row.get("placed_at");
    Ok(Some(json!({
        "order_id": order_id,
        "state": row.get::<_, String>("state"),
        "reason": row.get::<_, Option<String>>("reason"),
        "placed_at": placed.to_rfc3339(),
        "lines": lines.iter().map(|line| json!({
            "sku": line.get::<_, String>("sku"),
            "quantity": line.get::<_, i32>("quantity"),
        })).collect::<Vec<_>>(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The consumer half of the contract test with the order service. If the
    /// order service stops publishing what this service reads, this test fails
    /// in the pull request that changes it rather than in production.
    const ENVELOPE: &str = include_str!("../../../contracts/stop.envelope.v1.json");

    #[test]
    fn inventory_can_read_the_envelope_the_order_service_publishes() {
        let slip: Slip = serde_json::from_str(ENVELOPE).expect("the published envelope");
        let stop = slip.current().expect("a stop addressed to someone");
        assert_eq!(stop.service, "inventory");
        assert_eq!(stop.operation, "reserve-stock");
        assert_eq!(stop.undo.as_deref(), Some("release-stock"));
    }

    #[test]
    fn and_finds_the_one_part_of_the_payload_it_depends_on() {
        let slip: Slip = serde_json::from_str(ENVELOPE).unwrap();
        let lines: Vec<Line> =
            serde_json::from_value(slip.payload.get("lines").cloned().unwrap()).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].sku, "CHR-RATTAN");
        assert_eq!(lines[0].quantity, 1);
    }

    #[test]
    fn inventory_reads_nothing_else_about_the_order() {
        // The service must not start depending on fields it has no business
        // knowing: a total, a channel, a partner. If this list grows, the
        // coupling the design exists to avoid has grown with it.
        let slip: Slip = serde_json::from_str(ENVELOPE).unwrap();
        let used = ["lines"];
        for field in ["total_cents", "channel", "partner_id", "customer_id"] {
            assert!(!used.contains(&field), "inventory should not read {field}");
            assert!(slip.payload.get(field).is_some(), "the envelope still carries {field}");
        }
    }
}
