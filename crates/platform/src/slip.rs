//! The routing slip.
//!
//! This is the one idea the whole version turns on. A checkout is not a method
//! that calls four services in order; it is a *document* that lists the stops
//! it still has to make, and that document travels with the work. Each service
//! reads the slip, does the one thing the slip asks of it, writes down what it
//! did, and forwards the slip to whatever the slip says comes next.
//!
//! Hohpe and Woolf (2003) call this a Routing Slip. The consequence worth
//! having is that the route is data: adding a step to checkout is an edit to a
//! template, not a change to the order service, which does not know and does
//! not need to know which services exist.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One stop on the route. `service` names the stream it is delivered to, and
/// `undo` names the operation that reverses it if a later stop fails. A stop
/// with no `undo` is one that cannot be taken back.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stop {
    pub service: String,
    pub operation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
    /// A stop that happens whichever way the slip went. Telling the customer
    /// is the example: abandoning it on the way back would mean a cancelled
    /// order that nobody is told about, which was a real defect in the first
    /// version of this design.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
    /// Arguments the template fixes for this stop, such as a points rate.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, serde_json::Value>,
}

/// What a stop did, written onto the slip as it leaves.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Visit {
    pub service: String,
    pub operation: String,
    pub outcome: String,
    pub at: chrono::DateTime<chrono::Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

/// A debt the slip has incurred: a thing that has been done and would have to
/// be undone. The stack is popped in reverse, which is the only ordering that
/// is ever correct.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Owed {
    pub service: String,
    pub operation: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Direction {
    /// Working through `remaining`, front to back.
    Forward,
    /// Working through `owed`, back to front.
    Unwinding,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Slip {
    pub slip_id: String,
    pub order_id: String,
    pub correlation_id: String,
    /// Which template built this slip, so a support call can be answered with
    /// "it was routed by checkout v2" rather than a guess.
    pub itinerary: String,
    pub direction: Direction,
    pub remaining: Vec<Stop>,
    pub owed: Vec<Owed>,
    pub visited: Vec<Visit>,
    pub payload: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl Slip {
    /// The stream the slip should be delivered to next, or `None` when it is
    /// finished and belongs back with the order service.
    pub fn next_service(&self) -> Option<String> {
        match self.direction {
            Direction::Forward => self.remaining.first().map(|s| s.service.clone()),
            // Pay what is owed first, newest debt first. Only once the slip
            // owes nothing does it make the stops that happen either way.
            Direction::Unwinding => self
                .owed
                .last()
                .map(|o| o.service.clone())
                .or_else(|| self.remaining.first().map(|s| s.service.clone())),
        }
    }

    /// The stop this service is being asked to perform.
    pub fn current(&self) -> Option<Stop> {
        match self.direction {
            Direction::Forward => self.remaining.first().cloned(),
            Direction::Unwinding => match self.owed.last() {
                Some(owed) => Some(Stop {
                    service: owed.service.clone(),
                    operation: owed.operation.clone(),
                    undo: None,
                    always: false,
                    settings: BTreeMap::new(),
                }),
                None => self.remaining.first().cloned(),
            },
        }
    }

    /// A stop succeeded: record the visit, drop the stop, and take on the debt
    /// if the stop declared one.
    pub fn advance(&mut self, visit: Visit, undo: Option<String>) {
        if self.remaining.is_empty() {
            self.visited.push(visit);
            return;
        }
        let stop = self.remaining.remove(0);
        // A slip on its way back does not take on new debts: it is already
        // giving everything back.
        if self.direction == Direction::Forward {
            if let Some(operation) = undo {
                self.owed.push(Owed { service: stop.service.clone(), operation });
            }
        }
        self.visited.push(visit);
    }

    /// A stop refused. Everything still to do is abandoned and the slip turns
    /// around; what it already owes is what it will now pay back.
    pub fn turn_around(&mut self, visit: Visit, reason: String) {
        // Everything optional is abandoned; the stops marked `always` are kept
        // and happen after the debts are paid.
        self.remaining.retain(|stop| stop.always);
        self.visited.push(visit);
        self.direction = Direction::Unwinding;
        self.failure = Some(reason);
    }

    /// A debt has been paid.
    pub fn settle(&mut self, visit: Visit) {
        self.owed.pop();
        self.visited.push(visit);
    }

    pub fn finished(&self) -> bool {
        match self.direction {
            Direction::Forward => self.remaining.is_empty(),
            Direction::Unwinding => self.owed.is_empty() && self.remaining.is_empty(),
        }
    }

    pub fn outcome(&self) -> &'static str {
        match (self.direction, self.failure.is_some()) {
            (Direction::Forward, _) => "CONFIRMED",
            (Direction::Unwinding, _) => "CANCELLED",
        }
    }
}

/// A template: the route a kind of order takes, read from a JSON file at
/// start-up. This is the file an operator edits to add a step.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Itinerary {
    pub name: String,
    pub version: u32,
    pub description: String,
    pub stops: Vec<Stop>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(service: &str, operation: &str, undo: Option<&str>) -> Stop {
        Stop {
            service: service.into(),
            operation: operation.into(),
            undo: undo.map(String::from),
            always: false,
            settings: BTreeMap::new(),
        }
    }

    fn visit(service: &str, operation: &str) -> Visit {
        Visit {
            service: service.into(),
            operation: operation.into(),
            outcome: "DONE".into(),
            at: crate::now(),
            detail: None,
        }
    }

    fn three_stop_slip() -> Slip {
        Slip {
            slip_id: "slip-1".into(),
            order_id: "order-1".into(),
            correlation_id: "corr-1".into(),
            itinerary: "checkout.v2".into(),
            direction: Direction::Forward,
            remaining: vec![
                stop("inventory", "reserve-stock", Some("release-stock")),
                stop("payment", "authorise-payment", Some("void-authorisation")),
                stop("notification", "send-confirmation", None),
            ],
            owed: Vec::new(),
            visited: Vec::new(),
            payload: serde_json::json!({}),
            failure: None,
            created_at: crate::now(),
        }
    }

    #[test]
    fn the_slip_names_its_own_next_stop() {
        let slip = three_stop_slip();
        assert_eq!(slip.next_service().as_deref(), Some("inventory"));
    }

    #[test]
    fn a_completed_stop_leaves_a_debt_only_when_it_declared_one() {
        let mut slip = three_stop_slip();
        slip.advance(visit("inventory", "reserve-stock"), Some("release-stock".into()));
        assert_eq!(slip.owed.len(), 1);
        slip.advance(visit("payment", "authorise-payment"), Some("void-authorisation".into()));
        assert_eq!(slip.owed.len(), 2);
        // Sending an e-mail cannot be undone, so it adds nothing to the stack.
        slip.advance(visit("notification", "send-confirmation"), None);
        assert_eq!(slip.owed.len(), 2);
        assert!(slip.finished());
        assert_eq!(slip.outcome(), "CONFIRMED");
    }

    #[test]
    fn a_stop_marked_always_still_happens_after_a_refusal() {
        // The defect this test exists for: the first version of this design
        // cleared the whole route on a refusal, so a cancelled order was never
        // mentioned to the customer.
        let mut slip = three_stop_slip();
        slip.remaining[2].always = true;
        slip.advance(visit("inventory", "reserve-stock"), Some("release-stock".into()));
        slip.turn_around(visit("payment", "authorise-payment"), "card declined".into());

        // The debt is paid first.
        assert_eq!(slip.current().unwrap().operation, "release-stock");
        slip.settle(visit("inventory", "release-stock"));

        // And only then is the customer told.
        assert!(!slip.finished(), "the slip is not done until the customer is told");
        assert_eq!(slip.current().unwrap().operation, "send-confirmation");
        slip.advance(visit("notification", "send-confirmation"), None);
        assert!(slip.finished());
        assert_eq!(slip.outcome(), "CANCELLED");
        assert!(slip.owed.is_empty(), "a slip on its way back takes on no new debts");
    }

    #[test]
    fn a_refusal_abandons_the_rest_of_the_route() {
        let mut slip = three_stop_slip();
        slip.advance(visit("inventory", "reserve-stock"), Some("release-stock".into()));
        slip.turn_around(visit("payment", "authorise-payment"), "card declined".into());
        assert_eq!(slip.direction, Direction::Unwinding);
        assert!(
            slip.remaining.is_empty(),
            "no optional stop after the refusal should still be pending"
        );
        assert_eq!(slip.failure.as_deref(), Some("card declined"));
        assert_eq!(slip.outcome(), "CANCELLED");
    }

    #[test]
    fn debts_are_paid_back_in_the_reverse_of_the_order_they_were_taken_on() {
        let mut slip = three_stop_slip();
        slip.advance(visit("inventory", "reserve-stock"), Some("release-stock".into()));
        slip.advance(visit("payment", "authorise-payment"), Some("void-authorisation".into()));
        slip.turn_around(visit("notification", "send-confirmation"), "no".into());

        // Payment was the last debt taken on, so it is the first paid back.
        assert_eq!(slip.next_service().as_deref(), Some("payment"));
        assert_eq!(slip.current().unwrap().operation, "void-authorisation");
        slip.settle(visit("payment", "void-authorisation"));

        assert_eq!(slip.next_service().as_deref(), Some("inventory"));
        assert_eq!(slip.current().unwrap().operation, "release-stock");
        slip.settle(visit("inventory", "release-stock"));

        assert!(slip.finished());
        assert_eq!(slip.next_service(), None, "a finished slip goes home, not onward");
    }

    #[test]
    fn a_route_with_an_extra_stop_needs_no_change_to_this_code() {
        // This is the whole argument: a four-stop route is handled by exactly
        // the same mechanics as a three-stop one.
        let mut slip = three_stop_slip();
        slip.remaining.insert(
            2,
            stop("loyalty", "award-points", Some("revoke-points")),
        );
        let mut seen = Vec::new();
        while !slip.finished() {
            let current = slip.current().unwrap();
            seen.push(current.operation.clone());
            slip.advance(visit(&current.service, &current.operation), current.undo.clone());
        }
        assert_eq!(
            seen,
            vec!["reserve-stock", "authorise-payment", "award-points", "send-confirmation"]
        );
        assert_eq!(slip.owed.len(), 3);
    }

    #[test]
    fn a_slip_survives_a_round_trip_through_json() {
        let slip = three_stop_slip();
        let text = serde_json::to_string(&slip).expect("a slip must serialise");
        let back: Slip = serde_json::from_str(&text).expect("and come back again");
        assert_eq!(back.remaining.len(), slip.remaining.len());
        assert_eq!(back.itinerary, slip.itinerary);
        assert_eq!(back.direction, slip.direction);
    }
}
