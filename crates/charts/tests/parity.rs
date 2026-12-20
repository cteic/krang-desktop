//! The Rust maths against the TypeScript it was ported from.
//!
//! `fixtures/parity.json` holds what `@cteic/charts` returns for fixed
//! inputs. `packages/charts/scripts/parity-fixtures.mjs` in the Foundry
//! repository writes it. Each test here gives Rust the same inputs and
//! compares: coordinates within 0.01, counts and text exactly.

use std::collections::BTreeSet;

use cteic_charts::bar_line::{
    BAR_LINE_MARGIN, BarLineOptions, BarLineWords, bar_line_geometry, describe_bar,
    describe_summary,
};
use cteic_charts::daily::{
    BucketSize, DailyCount, DateRange, bucket_daily_counts, fill_daily_counts,
    summarize_daily_counts, trailing_mean,
};
use cteic_charts::sankey::{
    DEFAULT_MARGIN, SankeyInput, SankeyLayoutOptions, SankeyLinkInput, SankeyNodeInput,
    layout_sankey,
};
use cteic_charts::sankey_marks::{
    SankeyLabelOptions, SankeyMark, layout_sankey_labels, read_sankey_mark, trace_sankey_path,
};
use cteic_charts::scale::{LinearScale, nice_number, nice_ticks};
use cteic_charts::words::{format_count, format_short_date};
use cteic_charts::{Day, path};
use serde_json::Value;

const FIXTURES: &str = include_str!("fixtures/parity.json");
/// The TypeScript rounds coordinates to two decimal places.
const COORDINATE: f64 = 0.01;
/// Sums and means are the same arithmetic in both, so they agree far closer.
const VALUE: f64 = 1e-9;

fn fixtures() -> Value {
    serde_json::from_str(FIXTURES).expect("the fixtures are JSON")
}

fn list<'a>(value: &'a Value, what: &str) -> &'a [Value] {
    let found = value.as_array();
    found.unwrap_or_else(|| panic!("{what} is not a list: {value}"))
}

fn number(value: &Value, what: &str) -> f64 {
    let found = value.as_f64();
    found.unwrap_or_else(|| panic!("{what} is not a number: {value}"))
}

fn text<'a>(value: &'a Value, what: &str) -> &'a str {
    let found = value.as_str();
    found.unwrap_or_else(|| panic!("{what} is not text: {value}"))
}

fn whole(value: &Value, what: &str) -> usize {
    let found = value.as_u64().and_then(|count| usize::try_from(count).ok());
    found.unwrap_or_else(|| panic!("{what} is not a whole number: {value}"))
}

fn day(value: &Value, what: &str) -> Day {
    let found = Day::parse(text(value, what));
    found.unwrap_or_else(|| panic!("{what} is not a day: {value}"))
}

fn optional_day(value: &Value, what: &str) -> Option<Day> {
    (!value.is_null()).then(|| day(value, what))
}

#[track_caller]
fn near(got: f64, want: &Value, within: f64, what: &str) {
    let want = number(want, what);
    let scale = want.abs().max(1.0);
    let allowed = if within == VALUE {
        within * scale
    } else {
        within
    };
    assert!(
        (got - want).abs() <= allowed,
        "{what}: Rust {got}, TypeScript {want}"
    );
}

/// The counts of a case. A date the TypeScript refuses is one `Day::parse`
/// refuses, so it never becomes a count.
fn counts(value: &Value) -> Vec<DailyCount> {
    let entries = list(value, "counts").iter();
    entries
        .filter_map(|entry| {
            let day = Day::parse(text(&entry["date"], "date"))?;
            Some(DailyCount::new(day, number(&entry["count"], "count")))
        })
        .collect()
}

fn bucket_size(value: &Value) -> BucketSize {
    match text(value, "bucket") {
        "day" => BucketSize::Day,
        "week" => BucketSize::Week,
        "month" => BucketSize::Month,
        other => panic!("no bucket size {other}"),
    }
}

#[test]
fn scales_and_ticks_match() {
    let fixtures = fixtures();
    let scales = &fixtures["scales"];
    for case in list(&scales["niceTicks"], "niceTicks") {
        let (min, max) = (number(&case["min"], "min"), number(&case["max"], "max"));
        let ticks = nice_ticks(min, max, whole(&case["count"], "count"));
        let want = list(&case["ticks"], "ticks");
        assert_eq!(
            ticks.len(),
            want.len(),
            "ticks from {min} to {max}: {ticks:?}"
        );
        for (got, want) in ticks.iter().zip(want) {
            near(*got, want, VALUE, "tick");
        }
    }
    for case in list(&scales["niceNumber"], "niceNumber") {
        let round = case["round"].as_bool().expect("round is a flag");
        let nice = nice_number(number(&case["value"], "value"), round);
        near(nice, &case["nice"], VALUE, "nice number");
    }
    for case in list(&scales["linear"], "linear") {
        let pair = |value: &Value| {
            let ends = list(value, "ends");
            [number(&ends[0], "start"), number(&ends[1], "end")]
        };
        let scale = LinearScale::new(pair(&case["domain"]), pair(&case["range"]));
        let values = list(&case["values"], "values").iter();
        for (value, want) in values.zip(list(&case["scaled"], "scaled")) {
            near(
                scale.at(number(value, "value")),
                want,
                VALUE,
                "scaled value",
            );
        }
    }
}

#[test]
fn daily_counts_match() {
    let fixtures = fixtures();
    let cases = list(&fixtures["dailyCounts"], "dailyCounts");
    assert!(cases.len() >= 10);
    for case in cases {
        let name = text(&case["name"], "name");
        let range = DateRange {
            from: optional_day(&case["range"]["from"], "from"),
            to: optional_day(&case["range"]["to"], "to"),
        };
        let filled = fill_daily_counts(&counts(&case["counts"]), range).expect("a short range");
        let want = list(&case["filled"], "filled");
        assert_eq!(filled.len(), want.len(), "{name}: days filled");
        for (got, want) in filled.iter().zip(want) {
            assert_eq!(got.day.to_string(), text(&want["date"], "date"), "{name}");
            near(got.count, &want["count"], VALUE, name);
        }

        for windowed in list(&case["means"], "means") {
            let window = whole(&windowed["windowDays"], "windowDays");
            let means = trailing_mean(&filled, window);
            let want = list(&windowed["means"], "means");
            assert_eq!(means.len(), want.len(), "{name}: means over {window}");
            for (got, want) in means.iter().zip(want) {
                assert_eq!(got.day.to_string(), text(&want["date"], "date"), "{name}");
                near(got.mean, &want["mean"], VALUE, name);
                assert_eq!(
                    got.observed_days,
                    whole(&want["observedDays"], "observedDays")
                );
                assert_eq!(Some(got.is_partial), want["isPartial"].as_bool(), "{name}");
            }
        }

        for sized in list(&case["buckets"], "buckets") {
            let buckets = bucket_daily_counts(&filled, bucket_size(&sized["size"]));
            let want = list(&sized["buckets"], "buckets");
            assert_eq!(
                buckets.len(),
                want.len(),
                "{name}: buckets by {}",
                sized["size"]
            );
            for (got, want) in buckets.iter().zip(want) {
                assert_eq!(
                    got.start.to_string(),
                    text(&want["start"], "start"),
                    "{name}"
                );
                assert_eq!(got.end.to_string(), text(&want["end"], "end"), "{name}");
                near(got.count, &want["count"], VALUE, name);
            }
        }

        let summary = summarize_daily_counts(&filled);
        let want = &case["summary"];
        near(summary.total, &want["total"], VALUE, name);
        near(summary.mean_per_day, &want["meanPerDay"], VALUE, name);
        assert_eq!(summary.days, whole(&want["days"], "days"), "{name}");
        assert_eq!(
            summary.active_days,
            whole(&want["activeDays"], "activeDays"),
            "{name}"
        );
        let peak = summary.peak.map(|peak| peak.day.to_string());
        assert_eq!(
            peak.as_deref(),
            want["peak"]["date"].as_str(),
            "{name}: peak"
        );
    }
}

#[test]
fn bar_and_line_geometry_matches() {
    let fixtures = fixtures();
    let cases = list(&fixtures["barLine"], "barLine");
    assert!(cases.len() >= 10);
    let words = BarLineWords {
        format_value: &format_count,
        format_day: &format_short_date,
        line_label: "7-day mean",
    };
    for case in cases {
        let name = text(&case["name"], "name");
        let data = counts(&case["data"]);
        let options = BarLineOptions {
            data: &data,
            from: optional_day(&case["from"], "from"),
            to: optional_day(&case["to"], "to"),
            mean_from: None,
            bucket: bucket_size(&case["bucket"]),
            window_days: whole(&case["windowDays"], "windowDays"),
            target: case["target"]["value"].as_f64(),
            width: number(&case["width"], "width"),
            height: number(&case["height"], "height"),
            margin: BAR_LINE_MARGIN,
        };
        let geometry = bar_line_geometry(&options).expect("a short range");
        let want = &case["geometry"];
        let Some(geometry) = geometry else {
            assert!(want.is_null(), "{name}: Rust drew nothing");
            continue;
        };

        let bars = list(&want["bars"], "bars");
        assert_eq!(geometry.bars.len(), bars.len(), "{name}: bars");
        for (got, want) in geometry.bars.iter().zip(bars) {
            assert_eq!(
                got.bucket.start.to_string(),
                text(&want["start"], "start"),
                "{name}"
            );
            assert_eq!(
                got.bucket.end.to_string(),
                text(&want["end"], "end"),
                "{name}"
            );
            near(got.bucket.count, &want["count"], VALUE, name);
            near(got.slot_x, &want["slotX"], COORDINATE, name);
            near(got.slot_width, &want["slotWidth"], COORDINATE, name);
            near(got.x, &want["x"], COORDINATE, name);
            near(got.y, &want["y"], COORDINATE, name);
            near(got.width, &want["width"], COORDINATE, name);
            near(got.height, &want["height"], COORDINATE, name);
            let mean = got.mean.expect("every bar ends on a day with a mean");
            assert_eq!(
                mean.day.to_string(),
                text(&want["mean"]["date"], "date"),
                "{name}"
            );
            near(mean.mean, &want["mean"]["mean"], VALUE, name);
            assert_eq!(
                Some(mean.is_partial),
                want["mean"]["isPartial"].as_bool(),
                "{name}"
            );
        }

        // The paths are text, so they must be the same to the last digit.
        assert_eq!(
            geometry.line_path(),
            text(&want["linePath"], "linePath"),
            "{name}"
        );
        let partial = text(&want["partialLinePath"], "partialLinePath");
        assert_eq!(geometry.partial_line_path(), partial, "{name}");

        let y_ticks = list(&want["yTicks"], "yTicks");
        assert_eq!(geometry.y_ticks.len(), y_ticks.len(), "{name}: y ticks");
        for (got, want) in geometry.y_ticks.iter().zip(y_ticks) {
            near(got.value, &want["value"], VALUE, name);
            near(got.position, &want["position"], COORDINATE, name);
        }
        let x_ticks = list(&want["xTicks"], "xTicks");
        assert_eq!(geometry.x_ticks.len(), x_ticks.len(), "{name}: x ticks");
        for (got, want) in geometry.x_ticks.iter().zip(x_ticks) {
            assert_eq!(got.day.to_string(), text(&want["date"], "date"), "{name}");
            near(got.position, &want["position"], COORDINATE, name);
        }
        match geometry.target_y {
            Some(target_y) => near(target_y, &want["targetY"], COORDINATE, name),
            None => assert!(want["targetY"].is_null(), "{name}: target"),
        }
        near(geometry.baseline, &want["baseline"], COORDINATE, name);

        let bar_words = list(&case["barWords"], "barWords");
        for (bar, want) in geometry.bars.iter().zip(bar_words) {
            assert_eq!(describe_bar(bar, &words), text(want, "bar words"), "{name}");
        }
        let summary = describe_summary(&geometry.summary, &words);
        assert_eq!(
            summary,
            text(&case["summaryWords"], "summaryWords"),
            "{name}"
        );
    }
}

fn sankey_input(value: &Value) -> SankeyInput {
    let node = |node: &Value| SankeyNodeInput {
        id: text(&node["id"], "id").to_owned(),
        label: text(&node["label"], "label").to_owned(),
        column: node["column"].as_i64().expect("a whole column"),
        color: node["color"].as_str().map(str::to_owned),
    };
    let link = |link: &Value| {
        let (source, target) = (
            text(&link["source"], "source"),
            text(&link["target"], "target"),
        );
        SankeyLinkInput::new(source, target, number(&link["value"], "value"))
    };
    SankeyInput {
        nodes: list(&value["nodes"], "nodes").iter().map(node).collect(),
        links: list(&value["links"], "links").iter().map(link).collect(),
    }
}

fn sankey_options(value: &Value) -> SankeyLayoutOptions {
    let or = |value: &Value, default: f64| value.as_f64().unwrap_or(default);
    let mut options = SankeyLayoutOptions::new(
        number(&value["width"], "width"),
        number(&value["height"], "height"),
    );
    options.node_width = or(&value["nodeWidth"], options.node_width);
    options.node_gap = or(&value["nodeGap"], options.node_gap);
    let margin = &value["margin"];
    options.margin.top = or(&margin["top"], DEFAULT_MARGIN.top);
    options.margin.right = or(&margin["right"], DEFAULT_MARGIN.right);
    options.margin.bottom = or(&margin["bottom"], DEFAULT_MARGIN.bottom);
    options.margin.left = or(&margin["left"], DEFAULT_MARGIN.left);
    options
}

fn label_options(value: &Value) -> SankeyLabelOptions {
    let mut options = SankeyLabelOptions::new(number(&value["height"], "height"));
    options.line_height = value["lineHeight"].as_f64().unwrap_or(options.line_height);
    options.offset = value["offset"].as_f64().unwrap_or(options.offset);
    if !value["maxCharacters"].is_null() {
        options.max_characters = whole(&value["maxCharacters"], "maxCharacters");
    }
    options
}

fn ids(value: &Value) -> BTreeSet<String> {
    let ids = list(value, "ids").iter();
    ids.map(|id| text(id, "id").to_owned()).collect()
}

#[test]
fn sankey_layout_marks_and_labels_match() {
    let fixtures = fixtures();
    let cases = list(&fixtures["sankey"], "sankey");
    assert!(cases.len() >= 6);
    for case in cases {
        let name = text(&case["name"], "name");
        let layout = layout_sankey(
            &sankey_input(&case["input"]),
            &sankey_options(&case["options"]),
        );
        let want = &case["layout"];
        near(layout.scale, &want["scale"], VALUE, name);
        near(layout.total, &want["total"], VALUE, name);

        let nodes = list(&want["nodes"], "nodes");
        assert_eq!(layout.nodes.len(), nodes.len(), "{name}: nodes");
        for (got, want) in layout.nodes.iter().zip(nodes) {
            assert_eq!(got.id, text(&want["id"], "id"), "{name}");
            assert_eq!(got.label, text(&want["label"], "label"), "{name}");
            assert_eq!(got.column, whole(&want["column"], "column"), "{name}");
            assert_eq!(got.color.as_deref(), want["color"].as_str(), "{name}");
            near(got.value, &want["value"], VALUE, name);
            near(got.x, &want["x"], COORDINATE, name);
            near(got.y, &want["y"], COORDINATE, name);
            near(got.width, &want["width"], COORDINATE, name);
            near(got.height, &want["height"], COORDINATE, name);
        }

        let links = list(&want["links"], "links");
        assert_eq!(layout.links.len(), links.len(), "{name}: links");
        for (got, want) in layout.links.iter().zip(links) {
            assert_eq!(got.id, text(&want["id"], "id"), "{name}");
            assert_eq!(got.source, text(&want["source"], "source"), "{name}");
            assert_eq!(got.target, text(&want["target"], "target"), "{name}");
            near(got.value, &want["value"], VALUE, name);
            near(got.thickness, &want["thickness"], COORDINATE, name);
            near(got.source_y, &want["sourceY"], COORDINATE, name);
            near(got.target_y, &want["targetY"], COORDINATE, name);
            assert_eq!(
                got.path_svg(),
                text(&want["path"], "path"),
                "{name}: {}",
                got.id
            );
            assert_eq!(path::to_svg(&got.path), got.path_svg());
        }

        let labels = layout_sankey_labels(&layout, &label_options(&case["labelOptions"]));
        let want_labels = list(&case["labels"], "labels");
        assert_eq!(labels.len(), want_labels.len(), "{name}: labels");
        for (got, want) in labels.iter().zip(want_labels) {
            assert_eq!(got.node_id, text(&want["nodeId"], "nodeId"), "{name}");
            assert_eq!(got.text, text(&want["text"], "text"), "{name}");
            near(got.count, &want["count"], VALUE, name);
            near(got.x, &want["x"], COORDINATE, name);
            near(got.y, &want["y"], COORDINATE, name);
        }

        for marked in list(&case["marks"], "marks") {
            let id = text(&marked["mark"]["id"], "id").to_owned();
            let mark = match text(&marked["mark"]["kind"], "kind") {
                "node" => SankeyMark::Node(id),
                _ => SankeyMark::Link(id),
            };
            let trace = trace_sankey_path(&layout, Some(&mark));
            assert_eq!(trace.node_ids, ids(&marked["nodeIds"]), "{name}: {mark:?}");
            assert_eq!(trace.link_ids, ids(&marked["linkIds"]), "{name}: {mark:?}");

            let reading = read_sankey_mark(&layout, &mark);
            let want = &marked["reading"];
            let Some(reading) = reading else {
                assert!(want.is_null(), "{name}: no reading for {mark:?}");
                continue;
            };
            assert_eq!(reading.text, text(&want["text"], "text"), "{name}");
            assert_eq!(reading.label, text(&want["label"], "label"), "{name}");
            near(reading.count, &want["count"], VALUE, name);
            near(reading.denominator, &want["denominator"], VALUE, name);
            match reading.share {
                Some(share) => near(share, &want["share"], VALUE, name),
                None => assert!(want["share"].is_null(), "{name}: share"),
            }
        }
    }
}
