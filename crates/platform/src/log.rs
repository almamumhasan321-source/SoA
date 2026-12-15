//! One log line shape, for every service.
//!
//! Every line is a JSON object carrying the same keys, because the alternative
//! is the case's current position: logs on local disks that nobody can search.
//! The correlation identifier is the field that makes one customer action one
//! query across six services.

use serde::Serialize;

#[derive(Serialize)]
struct Line<'a> {
    time: String,
    level: &'a str,
    service: &'a str,
    event: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    correlation_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    order_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slip_id: Option<&'a str>,
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    fields: serde_json::Value,
}

/// The service name is read once at start-up from the environment, so a
/// container cannot run one service and claim in its logs to be another.
pub struct Logger {
    service: String,
}

impl Logger {
    pub fn new(service: impl Into<String>) -> Self {
        Self { service: service.into() }
    }

    pub fn event(&self, event: &str, fields: serde_json::Value) {
        self.write("INFO", event, None, None, None, fields);
    }

    pub fn about(
        &self,
        level: &str,
        event: &str,
        correlation_id: Option<&str>,
        order_id: Option<&str>,
        slip_id: Option<&str>,
        fields: serde_json::Value,
    ) {
        self.write(level, event, correlation_id, order_id, slip_id, fields);
    }

    fn write(
        &self,
        level: &str,
        event: &str,
        correlation_id: Option<&str>,
        order_id: Option<&str>,
        slip_id: Option<&str>,
        fields: serde_json::Value,
    ) {
        let line = Line {
            time: crate::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            level,
            service: &self.service,
            event,
            correlation_id,
            order_id,
            slip_id,
            fields,
        };
        match serde_json::to_string(&line) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("{{\"level\":\"ERROR\",\"event\":\"log.failed\",\"detail\":\"{error}\"}}"),
        }
    }
}
