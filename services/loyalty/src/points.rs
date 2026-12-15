//! How many points a basket earns.
//!
//! The rate is not compiled in: it arrives on the slip, in the settings the
//! itinerary fixed for this stop. Running a double-points weekend is therefore
//! an edit to a JSON file, which is the same argument the whole version makes.

pub const DEFAULT_PER_EURO: i64 = 1;

/// Points are awarded on whole euros. Rounding down is deliberate: a customer
/// is never surprised by fewer points than the shop's own arithmetic promised.
pub fn earned(total_cents: i64, per_euro: i64) -> i32 {
    if total_cents <= 0 || per_euro <= 0 {
        return 0;
    }
    let whole_euros = total_cents / 100;
    (whole_euros * per_euro).clamp(0, i32::MAX as i64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_basket_earns_one_point_per_euro_by_default() {
        assert_eq!(earned(37_500, DEFAULT_PER_EURO), 375);
    }

    #[test]
    fn the_itinerary_can_double_the_rate() {
        assert_eq!(earned(37_500, 2), 750);
    }

    #[test]
    fn part_euros_do_not_earn() {
        assert_eq!(earned(37_599, 1), 375);
    }

    #[test]
    fn nothing_earns_nothing() {
        assert_eq!(earned(0, 2), 0);
    }

    #[test]
    fn a_nonsense_rate_earns_nothing_rather_than_panicking() {
        assert_eq!(earned(10_000, 0), 0);
        assert_eq!(earned(10_000, -5), 0);
    }
}
