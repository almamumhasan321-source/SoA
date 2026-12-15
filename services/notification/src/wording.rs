//! What the customer is actually told.
//!
//! Kept apart from the sending so that it can be read, reviewed and tested by
//! someone who does not write Rust. A customer whose card was declined should
//! be told what to do next, not shown a reason code.

pub struct Message {
    pub subject: String,
    pub body: String,
}

pub fn compose(template: &str, reference: &str, reason: Option<&str>, points: Option<i64>) -> Message {
    match template {
        "ORDER_CONFIRMED" => {
            let mut body = format!(
                "Thank you. Your order {reference} is confirmed and we are preparing it for dispatch."
            );
            if let Some(points) = points {
                if points > 0 {
                    body.push_str(&format!(" You have earned {points} loyalty points."));
                }
            }
            Message { subject: format!("Your MaltaShop order {reference}"), body }
        }
        "ORDER_CANCELLED" => {
            // The reason arrives as a clause, not a sentence, because it is
            // written by the service that refused. Pasting it in as-is left
            // the customer reading a message that began in the middle of a
            // thought and in lower case.
            let opening = match reason {
                Some(reason) => format!("We could not complete your order {reference} because {reason}."),
                None => format!("We could not complete your order {reference}."),
            };
            Message {
                subject: format!("We could not complete order {reference}"),
                body: format!(
                    "{opening} Nothing has been charged and the items are back on sale. \
                     Please try again with another card, or reply to this message and we \
                     will help."
                ),
            }
        }
        other => Message {
            subject: format!("MaltaShop order {reference}"),
            body: format!("There is an update on your order ({other})."),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirmation_names_the_order() {
        let message = compose("ORDER_CONFIRMED", "MT-ACDEFG", None, None);
        assert!(message.subject.contains("MT-ACDEFG"));
        assert!(message.body.contains("confirmed"));
    }

    #[test]
    fn a_confirmation_mentions_points_only_when_there_are_some() {
        assert!(compose("ORDER_CONFIRMED", "MT-ACDEFG", None, Some(375))
            .body
            .contains("375 loyalty points"));
        assert!(!compose("ORDER_CONFIRMED", "MT-ACDEFG", None, Some(0))
            .body
            .contains("loyalty points"));
        assert!(!compose("ORDER_CONFIRMED", "MT-ACDEFG", None, None)
            .body
            .contains("loyalty points"));
    }

    #[test]
    fn a_cancellation_carries_the_reason_and_says_nothing_was_charged() {
        let message = compose(
            "ORDER_CANCELLED",
            "MT-ACDEFG",
            Some("the amount is above this cardholder's ceiling of EUR 950.00"),
            None,
        );
        assert!(message.body.contains("ceiling"));
        assert!(message.body.contains("Nothing has been charged"));
    }

    /// The reason a service gives is a clause in lower case, so pasting it in
    /// first produced a message that began in the middle of a thought. Both
    /// forms have to start with a capital letter and name the order.
    #[test]
    fn a_cancellation_reads_as_a_sentence_with_or_without_a_reason() {
        for reason in [Some("the card was declined"), None] {
            let body = compose("ORDER_CANCELLED", "MT-ACDEFG", reason, None).body;
            let first = body.chars().next().expect("a body");
            assert!(first.is_uppercase(), "the message began with {first:?}: {body}");
            assert!(body.starts_with("We could not complete your order MT-ACDEFG"));
        }
    }

    #[test]
    fn an_unknown_template_does_not_panic() {
        assert!(compose("SOMETHING_NEW", "MT-ACDEFG", None, None)
            .subject
            .contains("MT-ACDEFG"));
    }
}
