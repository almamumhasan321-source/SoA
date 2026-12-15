//! Redis Streams: the road the slip travels on.
//!
//! One stream per service, one consumer group per service. A stream is an
//! append-only log with acknowledgement, so a slip that a service took but did
//! not finish stays in that consumer's pending list and can be claimed by
//! another instance. That is the property this design needs and a plain
//! pub/sub channel does not have.

use anyhow::Context;
use redis::streams::{StreamReadOptions, StreamReadReply};
use redis::AsyncCommands;

pub const GROUP: &str = "workers";

/// The stream a service's slips are delivered to.
pub fn stop_stream(service: &str) -> String {
    format!("maltashop:stop:{service}")
}

/// Where a finished slip goes back to.
pub const DONE_STREAM: &str = "maltashop:slip:done";

/// Domain events, for anybody who wants to read them. Nothing on the checkout
/// path waits for a reader of this stream.
pub const EVENT_STREAM: &str = "maltashop:events";

pub async fn connect(url: &str) -> anyhow::Result<redis::aio::MultiplexedConnection> {
    let client = redis::Client::open(url).context("redis url")?;
    let connection = client
        .get_multiplexed_async_connection()
        .await
        .context("redis connection")?;
    Ok(connection)
}

/// Creates the consumer group, tolerating the usual "it already exists".
pub async fn ensure_group(
    connection: &mut redis::aio::MultiplexedConnection,
    stream: &str,
) -> anyhow::Result<()> {
    let created: redis::RedisResult<()> = connection
        .xgroup_create_mkstream(stream, GROUP, "0")
        .await;
    match created {
        Ok(()) => Ok(()),
        Err(error) if error.to_string().contains("BUSYGROUP") => Ok(()),
        Err(error) => Err(error).context(format!("creating group on {stream}")),
    }
}

/// Appends one JSON document to a stream.
pub async fn send(
    connection: &mut redis::aio::MultiplexedConnection,
    stream: &str,
    body: &serde_json::Value,
) -> anyhow::Result<String> {
    let text = serde_json::to_string(body)?;
    let id: String = connection
        .xadd(stream, "*", &[("body", text.as_str())])
        .await
        .context(format!("appending to {stream}"))?;
    Ok(id)
}

/// One delivery: the stream entry's id, and the document it carried.
pub struct Delivery {
    pub id: String,
    pub body: serde_json::Value,
}

/// Blocks for up to `block_ms` waiting for work addressed to this consumer.
pub async fn receive(
    connection: &mut redis::aio::MultiplexedConnection,
    stream: &str,
    consumer: &str,
    block_ms: usize,
) -> anyhow::Result<Vec<Delivery>> {
    let options = StreamReadOptions::default()
        .group(GROUP, consumer)
        .block(block_ms)
        .count(8);
    let reply: Option<StreamReadReply> = connection
        .xread_options(&[stream], &[">"], &options)
        .await
        .context(format!("reading {stream}"))?;

    let mut out = Vec::new();
    let Some(reply) = reply else { return Ok(out) };
    for key in reply.keys {
        for entry in key.ids {
            let raw: Option<String> = entry.get("body");
            let Some(raw) = raw else { continue };
            match serde_json::from_str(&raw) {
                Ok(body) => out.push(Delivery { id: entry.id.clone(), body }),
                Err(error) => {
                    // A document that is not JSON cannot be retried into
                    // working, so it is acknowledged and set aside rather than
                    // left to block the group for everybody.
                    tracing::error!(stream, id = %entry.id, %error, "unparseable entry quarantined");
                    let _: redis::RedisResult<i64> =
                        connection.xack(stream, GROUP, &[entry.id.clone()]).await;
                    let _: redis::RedisResult<String> = connection
                        .xadd(
                            "maltashop:quarantine",
                            "*",
                            &[("stream", stream), ("body", raw.as_str())],
                        )
                        .await;
                }
            }
        }
    }
    Ok(out)
}

pub async fn ack(
    connection: &mut redis::aio::MultiplexedConnection,
    stream: &str,
    id: &str,
) -> anyhow::Result<()> {
    let _: i64 = connection
        .xack(stream, GROUP, &[id])
        .await
        .context("acknowledging")?;
    Ok(())
}
