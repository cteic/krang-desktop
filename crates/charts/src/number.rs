//! Rounding that gives the same digits as the TypeScript.

const PRECISION: f64 = 100.0;

/// The nearest whole number, with a half going up. Rust's `round` sends a
/// half away from zero, which differs below zero.
pub(crate) fn round_half_up(value: f64) -> f64 {
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    // Minus zero prints as "-0". Adding zero turns it into zero.
    rounded + 0.0
}

/// Two decimal places, so a layout prints the same on every machine.
pub(crate) fn round2(value: f64) -> f64 {
    round_half_up(value * PRECISION) / PRECISION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_goes_up_on_both_sides_of_zero() {
        assert_eq!(round_half_up(2.5), 3.0);
        assert_eq!(round_half_up(-2.5), -2.0);
        assert_eq!(round_half_up(-2.51), -3.0);
        assert_eq!(round_half_up(0.499_999_999_999_999_94), 0.0);
    }

    #[test]
    fn nothing_rounds_to_minus_zero() {
        assert!(round2(-0.001).is_sign_positive());
        assert_eq!(round2(1.005), 1.0);
        assert_eq!(round2(134.495), 134.5);
    }
}
