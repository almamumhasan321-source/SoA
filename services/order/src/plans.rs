//! Reading the itinerary templates, and turning one into a slip.
//!
//! This is the file that makes the version's argument. Nowhere in the order
//! service is the word "inventory" or "loyalty" written: the services a
//! checkout visits come out of a JSON file, so adding a step to checkout is an
//! edit to data and a restart, not a change to this code and a release.

use platform::slip::{Direction, Itinerary, Slip};
use std::collections::BTreeMap;
use std::path::Path;

pub fn load(directory: &str) -> anyhow::Result<BTreeMap<String, Itinerary>> {
    let mut found = BTreeMap::new();
    let path = Path::new(directory);
    let entries = std::fs::read_dir(path)
        .map_err(|error| anyhow::anyhow!("cannot read {directory}: {error}"))?;
    for entry in entries {
        let entry = entry?;
        if entry.path().extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path())?;
        let itinerary: Itinerary = serde_json::from_str(&text)
            .map_err(|error| anyhow::anyhow!("{:?}: {error}", entry.path()))?;
        found.insert(key(&itinerary.name, itinerary.version), itinerary);
    }
    if found.is_empty() {
        anyhow::bail!("no itineraries found in {directory}");
    }
    Ok(found)
}

pub fn key(name: &str, version: u32) -> String {
    format!("{name}.v{version}")
}

/// Builds the slip an order will travel on. Every stop is copied from the
/// template, so the route is fixed at the moment the order is placed: an
/// operator changing the template does not re-route orders already in flight.
pub fn slip_for(
    itinerary: &Itinerary,
    order_id: &str,
    correlation_id: &str,
    payload: serde_json::Value,
) -> Slip {
    Slip {
        slip_id: uuid::Uuid::new_v4().to_string(),
        order_id: order_id.to_string(),
        correlation_id: correlation_id.to_string(),
        itinerary: key(&itinerary.name, itinerary.version),
        direction: Direction::Forward,
        remaining: itinerary.stops.clone(),
        owed: Vec::new(),
        visited: Vec::new(),
        payload,
        failure: None,
        created_at: platform::now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The producer half of the contract test with the inventory service. The
    /// file is the agreement; this test is the order service's promise to keep
    /// it. See services/inventory/src/stock.rs for the consumer's half.
    const ENVELOPE: &str = include_str!("../../../contracts/stop.envelope.v1.json");

    fn payload() -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(ENVELOPE).unwrap()["payload"].clone()
    }

    #[test]
    fn what_this_service_publishes_still_has_the_shape_the_contract_fixed() {
        let templates = load(concat!(env!("CARGO_MANIFEST_DIR"), "/itineraries")).unwrap();
        let v2 = templates.get("checkout.v2").expect("checkout.v2");
        let built = serde_json::to_value(slip_for(
            v2,
            "c9b1706c-3dce-4db8-bb02-0dc375d3781e",
            "90115613-38e3-45d8-a935-a96f5327655b",
            payload(),
        ))
        .unwrap();

        let frozen: serde_json::Value = serde_json::from_str(ENVELOPE).unwrap();
        for key in frozen.as_object().unwrap().keys() {
            if key.starts_with('_') {
                continue;
            }
            assert!(built.get(key).is_some(), "the envelope lost the key {key:?}");
        }
        // The route is the part consumers act on, so it is compared exactly.
        assert_eq!(built["remaining"], frozen["remaining"]);
        assert_eq!(built["direction"], "FORWARD");
        assert_eq!(built["owed"].as_array().unwrap().len(), 0);
        assert_eq!(built["visited"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn a_slip_is_fixed_at_the_moment_it_is_issued() {
        let templates = load(concat!(env!("CARGO_MANIFEST_DIR"), "/itineraries")).unwrap();
        let v2 = slip_for(templates.get("checkout.v2").unwrap(), "o", "c", payload());
        let v3 = slip_for(templates.get("checkout.v3").unwrap(), "o", "c", payload());
        assert_eq!(v2.remaining.len(), 3);
        assert_eq!(v3.remaining.len(), 4);
        // An order already travelling under v2 is not re-routed by a later
        // template becoming active, because the stops were copied onto it.
        assert!(!v2.remaining.iter().any(|stop| stop.service == "loyalty"));
    }
}
