# Charts

Chart maths lives in its own crate, `crates/charts` (`cteic-charts`). It
turns data into positions, sizes, tick values and paths. It draws nothing
and depends on nothing, so any Rust app can use it. The app paints the
result on an iced canvas.

The maths is a port of the TypeScript in `@cteic/charts`, in the Foundry
repository. Both give the same geometry for the same input.

## What the crate has

| Module | Gives | Example |
| --- | --- | --- |
| `scale` | A linear scale and round axis values | `nice_ticks(0.0, 39.0, 5)` is 0, 10, 20, 30, 40 |
| `day` | A calendar day with no time zone | `Day::parse("2025-03-01")` |
| `daily` | Gaps filled, a trailing mean, weeks and months, a summary | A 7-day mean of steps a day |
| `bar_line` | Bars and a mean line on one axis from zero | The usage pane's daily chart |
| `sankey` | Flows between columns, as rectangles and ribbons | Income, through accounts, to spending |
| `sankey_marks` | A mark's route, its count as a sentence, label places | "Gas to Heat: 20 of 45 (44.4%)" |
| `sankey_hit` | The node or ribbon at a point | What the pointer is on, in a canvas |
| `path` | Path steps, and the same path as SVG text | `M20,8L192,71Z` |
| `words` | Counts and days as text | `format_count(3910.75)` is "3,910.75" |

Not ported: candles, indicators, depth, log scales and stock-to-flow.

## Draw a chart

1. Turn your data into `DailyCount` values: one `Day` and one count each.
2. Call `bar_line_geometry` with the canvas width and height.
3. Paint the bars, the two lines and the ticks it returns.
4. Show every number as text beside the canvas.

Step 4 is a rule. A canvas is one picture: nothing in it can be focused,
copied or read aloud. `src/app/usage/plot.rs` is the worked example, and
`src/app/usage/chart.rs` puts its numbers in a note and a table.

`partial_line` is the mean over the first days, which have less than a full
window behind them. Draw it dashed. Pass six earlier days in `data` and set
`from`, and the 7-day mean is full from the first bar.

Set `mean_from` to the day the counting began when the chart starts before
it. Days before it then have no mean, and empty days before it do not thin
the first means. Example: a ledger three days old has a mean over 1, 2 and
3 days, drawn dashed, and no line before its first day.

## Draw a flow diagram

1. Give each node an id, a label and a column, and each link two ids and a
   value, in a `SankeyInput`.
2. Call `layout_sankey` with the canvas size. Leave a right margin for the
   last column's labels.
3. Fill each link's `path`, then each node's rectangle, then the labels
   from `layout_sankey_labels`.
4. On a pointer move, `sankey_mark_at` gives the mark under it.
   `trace_sankey_path` gives every route through it, to draw stronger.
   `read_sankey_mark` gives its sentence.
5. Put every link in a table beside the canvas.

`src/app/usage/ribbons.rs` is the worked example. `src/app/usage/flow.rs`
adds the data up and writes the table.

## Where Rust and TypeScript differ

| Matter | TypeScript | Rust |
| --- | --- | --- |
| A day | Text, `YYYY-MM-DD` | `Day`, parsed once. Text that is not a real day never becomes one |
| A range over 3,660 days | Throws `RangeError` | Returns `Err(TooManyDays)` |
| A path | SVG text | Steps, with `to_svg` for the same text |
| A long Sankey label | Cut between whole graphemes | Cut between characters. An emoji made of several can split |
| Bar and line margins | Fixed | `margin` in the options, with the same default |
| Where the mean starts | The first day of the data or of the chart | The same, or `mean_from` when set |
| The mark at a point | The browser finds it | `sankey_mark_at` |

## Check the two agree

`crates/charts/tests/fixtures/parity.json` is what the TypeScript returns
for fixed inputs. `crates/charts/tests/parity.rs` gives Rust the same inputs
and compares: coordinates within 0.01, path text and sentences exactly.

When the TypeScript changes, write the file again from a Foundry checkout:

```sh
pnpm --filter @cteic/charts build
node packages/charts/scripts/parity-fixtures.mjs <desktop>/crates/charts/tests/fixtures/parity.json
```

Then run `cargo test` here. A failure names the case and both values.
