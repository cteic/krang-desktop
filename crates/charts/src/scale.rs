//! A linear scale, and round tick values for an axis.

/// Maps a value in `domain` to a position in `range`, in a straight line.
/// Values outside the domain map outside the range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearScale {
    domain: [f64; 2],
    range: [f64; 2],
}

impl LinearScale {
    pub const fn new(domain: [f64; 2], range: [f64; 2]) -> Self {
        Self { domain, range }
    }

    /// The position of `value`. A domain with no width maps everything to
    /// the start of the range.
    pub fn at(&self, value: f64) -> f64 {
        let domain_span = self.domain[1] - self.domain[0];
        if domain_span == 0.0 {
            return self.range[0];
        }
        let range_span = self.range[1] - self.range[0];
        self.range[0] + ((value - self.domain[0]) / domain_span) * range_span
    }
}

/// A round number near `value`: 1, 2, 5 or 10 times a power of ten. With
/// `round` it is the nearest one. Without, it is the first at or above.
pub fn nice_number(value: f64, round: bool) -> f64 {
    let exponent = value.log10().floor();
    let fraction = value / 10f64.powf(exponent);
    let nice = if round {
        match fraction {
            f if f < 1.5 => 1.0,
            f if f < 3.0 => 2.0,
            f if f < 7.0 => 5.0,
            _ => 10.0,
        }
    } else {
        match fraction {
            f if f <= 1.0 => 1.0,
            f if f <= 2.0 => 2.0,
            f if f <= 5.0 => 5.0,
            _ => 10.0,
        }
    };
    nice * 10f64.powf(exponent)
}

/// Twelve significant digits, which drops the error that adding steps
/// leaves behind: 0.30000000000000004 becomes 0.3.
fn to_precision_12(value: f64) -> f64 {
    format!("{value:.11e}").parse().unwrap_or(value)
}

/// About `count` round values that cover `min` to `max`, in order. The
/// first is at or below `min` and the last at or above `max`. Empty when
/// `max` is not above `min`, or `count` is below two.
pub fn nice_ticks(min: f64, max: f64, count: usize) -> Vec<f64> {
    if count < 2 {
        return Vec::new();
    }
    let range = nice_number(max - min, false);
    let step = nice_number(range / (count - 1) as f64, true);
    if !step.is_finite() || step <= 0.0 {
        return Vec::new();
    }
    let nice_min = (min / step).floor() * step;
    let nice_max = (max / step).ceil() * step;
    let mut ticks = Vec::new();
    let mut value = nice_min;
    while value <= nice_max + step * 0.5 {
        ticks.push(to_precision_12(value));
        value += step;
    }
    ticks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_maps_in_a_straight_line() {
        let scale = LinearScale::new([0.0, 100.0], [0.0, 200.0]);
        assert_eq!(scale.at(0.0), 0.0);
        assert_eq!(scale.at(50.0), 100.0);
        assert_eq!(scale.at(100.0), 200.0);
    }

    #[test]
    fn a_range_can_run_backwards_as_a_y_axis_does() {
        let scale = LinearScale::new([0.0, 100.0], [200.0, 0.0]);
        assert_eq!(scale.at(0.0), 200.0);
        assert_eq!(scale.at(100.0), 0.0);
    }

    #[test]
    fn a_domain_with_no_width_maps_to_the_start_of_the_range() {
        let scale = LinearScale::new([5.0, 5.0], [0.0, 100.0]);
        assert_eq!(scale.at(5.0), 0.0);
        assert_eq!(scale.at(9.0), 0.0);
    }

    #[test]
    fn ticks_are_round_and_cover_the_range() {
        let ticks = nice_ticks(0.0, 100.0, 5);
        assert_eq!(ticks, [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
        assert_eq!(nice_ticks(0.1, 0.5, 5), [0.1, 0.2, 0.3, 0.4, 0.5]);
    }

    #[test]
    fn a_number_goes_to_the_nearest_round_one() {
        assert_eq!(nice_number(11.0, true), 10.0);
        assert_eq!(nice_number(35.0, true), 50.0);
        assert_eq!(nice_number(75.0, true), 100.0);
        assert_eq!(nice_number(11.0, false), 20.0);
    }

    #[test]
    fn there_are_no_ticks_for_a_range_with_no_width() {
        assert!(nice_ticks(4.0, 4.0, 5).is_empty());
        assert!(nice_ticks(9.0, 2.0, 5).is_empty());
        assert!(nice_ticks(0.0, 10.0, 1).is_empty());
        assert!(nice_ticks(0.0, f64::NAN, 5).is_empty());
    }
}
