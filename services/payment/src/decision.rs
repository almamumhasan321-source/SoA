//! Whether a card is authorised, separated from everything around it.
//!
//! This is a pure function of the amount and the cardholder, which is what
//! lets it be tested without a database, a broker or a slip. The rules stand
//! in for a provider: in production the call goes out to the acquirer and the
//! card never passes through MaltaShop.

/// The ceiling this test cardholder's bank applies, in cents.
pub const CEILING_CENTS: i64 = 95_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Authorised,
    Declined(String),
}

pub fn decide(customer_id: &str, amount_cents: i64) -> Decision {
    if amount_cents <= 0 {
        return Decision::Declined("the amount must be greater than zero".into());
    }
    // A cardholder the provider has flagged. Having one deterministic decline
    // means the compensating path is exercised on every pipeline run.
    if customer_id.starts_with("MT-X-") {
        return Decision::Declined("this cardholder is flagged for review".into());
    }
    if amount_cents > CEILING_CENTS {
        return Decision::Declined(format!(
            "the amount is above this cardholder's ceiling of EUR {:.2}",
            CEILING_CENTS as f64 / 100.0
        ));
    }
    Decision::Authorised
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_basket_is_authorised() {
        assert_eq!(decide("MT-G-4406", 37_500), Decision::Authorised);
    }

    #[test]
    fn the_ceiling_itself_is_allowed() {
        assert_eq!(decide("MT-G-4406", CEILING_CENTS), Decision::Authorised);
    }

    #[test]
    fn a_cent_over_the_ceiling_is_declined() {
        match decide("MT-G-4406", CEILING_CENTS + 1) {
            Decision::Declined(reason) => assert!(reason.contains("ceiling")),
            other => panic!("expected a decline, got {other:?}"),
        }
    }

    #[test]
    fn a_flagged_cardholder_is_declined_whatever_the_amount() {
        match decide("MT-X-0001", 100) {
            Decision::Declined(reason) => assert!(reason.contains("flagged")),
            other => panic!("expected a decline, got {other:?}"),
        }
    }

    #[test]
    fn nothing_is_authorised_for_nothing() {
        assert!(matches!(decide("MT-G-4406", 0), Decision::Declined(_)));
    }
}
