//! The steps of a path. A drawing follows them. `to_svg` writes them as the
//! text an SVG `path` takes, which is also what the TypeScript returns.

use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    MoveTo(Point),
    LineTo(Point),
    /// A cubic curve to `to`, pulled towards `first` then `second`.
    CubicTo {
        first: Point,
        second: Point,
        to: Point,
    },
    Close,
}

/// A path as SVG text, such as `M20,8L192,71Z`.
pub fn to_svg(steps: &[Step]) -> String {
    let mut out = String::new();
    for step in steps {
        // Writing to a `String` cannot fail.
        let _ = match step {
            Step::MoveTo(to) => write!(out, "M{},{}", to.x, to.y),
            Step::LineTo(to) => write!(out, "L{},{}", to.x, to.y),
            Step::CubicTo { first, second, to } => write!(
                out,
                "C{},{},{},{},{},{}",
                first.x, first.y, second.x, second.y, to.x, to.y
            ),
            Step::Close => write!(out, "Z"),
        };
    }
    out
}

/// A line through every point in turn, as SVG text. Empty for no points.
pub fn polyline_to_svg(points: &[Point]) -> String {
    let steps: Vec<Step> = points
        .iter()
        .enumerate()
        .map(|(index, point)| match index {
            0 => Step::MoveTo(*point),
            _ => Step::LineTo(*point),
        })
        .collect();
    to_svg(&steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_written_as_svg_text() {
        let steps = [
            Step::MoveTo(Point::new(20.0, 8.0)),
            Step::CubicTo {
                first: Point::new(106.0, 8.0),
                second: Point::new(106.0, 8.5),
                to: Point::new(192.0, 8.5),
            },
            Step::LineTo(Point::new(192.0, 71.25)),
            Step::Close,
        ];
        assert_eq!(to_svg(&steps), "M20,8C106,8,106,8.5,192,8.5L192,71.25Z");
    }

    #[test]
    fn a_line_starts_with_a_move() {
        let points = [Point::new(1.0, 2.0), Point::new(3.5, 4.0)];
        assert_eq!(polyline_to_svg(&points), "M1,2L3.5,4");
        assert_eq!(polyline_to_svg(&[]), "");
    }
}
