//! Chart maths with no drawing. Each function turns data into numbers a
//! drawing can use: positions, sizes, tick values and paths. Nothing here
//! knows about a window, a colour or a font, so the same geometry can go to
//! an iced canvas, an SVG file or a test.
//!
//! The maths is a port of the TypeScript in `@cteic/charts`. The tests in
//! `tests/parity.rs` compare both on the same inputs, from a JSON file the
//! TypeScript wrote. Coordinates are rounded to two decimal places, as there,
//! and the same input always gives the same output.
//!
//! | Module | What it gives |
//! | --- | --- |
//! | [`scale`] | A linear scale, and round tick values for an axis |
//! | [`day`] | A calendar day with no time zone |
//! | [`daily`] | A count per day: gaps filled, trailing mean, buckets, summary |
//! | [`bar_line`] | Bars with a trailing mean line, on one axis from zero |
//! | [`sankey`] | Flows between columns of nodes, as rectangles and ribbons |
//! | [`sankey_marks`] | What a node or ribbon stands for, its route, and labels |
//! | [`sankey_hit`] | Which node or ribbon a point is on, for a drawing with no elements |
//! | [`path`] | The steps of a path, and the same path as SVG text |
//! | [`words`] | Numbers and days as text, to show beside a chart |

pub mod bar_line;
pub mod daily;
pub mod day;
mod number;
pub mod path;
pub mod sankey;
pub mod sankey_hit;
pub mod sankey_marks;
pub mod scale;
pub mod words;

pub use bar_line::{BarLineGeometry, BarLineOptions, bar_line_geometry};
pub use daily::{
    BucketSize, CountBucket, DailyCount, DailyMean, DailySummary, DateRange, TooManyDays,
    bucket_daily_counts, fill_daily_counts, summarize_daily_counts, trailing_mean,
};
pub use day::Day;
pub use path::{Point, Step};
pub use sankey::{SankeyInput, SankeyLayout, SankeyLayoutOptions, layout_sankey};
pub use scale::{LinearScale, nice_number, nice_ticks};
