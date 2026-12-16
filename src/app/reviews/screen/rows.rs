//! How the diff is drawn. Only the rows in view are built.

use std::ops::Range;

use iced::widget::{Column, Space, center, column, container, keyed_column, mouse_area};
use iced::widget::{rich_text, row, scrollable, span, text};
use iced::{Element, Length, Padding};

use crate::review::diff::Sign;
use crate::style::diff::{self as look, Fill, Inks, ROW};
use crate::style::{self, Mode, Tone, size, space};

use super::super::{Message, label, quiet};
use super::fetch::wrap;
use super::sheet::{Item, Row, Shown, cut, window};
use super::update::diff_id;
use super::{Screen, ScreenMessage, paint};

/// What one frame draws every row with.
struct Frame {
    mode: Mode,
    inks: Inks,
    columns: usize,
}

impl Screen {
    /// The rows in view, between two spaces as high as the rest.
    pub(super) fn rows(&self, id: u64, mode: Mode) -> Element<'_, Message> {
        let rows = &self.page.rows;
        if rows.is_empty() {
            return center(label("No lines to show.").style(style::muted)).into();
        }
        let view = window(rows, self.offset / ROW, self.bounds.height / ROW);
        let frame = Frame {
            mode,
            inks: Inks::of(mode),
            columns: self.columns(),
        };
        let top = rows.get(view.start).map_or(0, |row| row.top);
        let all = rows.last().map_or(0, |row| row.top + row.rows);
        let shown: usize = rows[view.clone()].iter().map(|row| row.rows).sum();
        let space = |rows: usize| Space::new().height(rows as f32 * ROW);
        let list = view.map(|at| (at, self.row(id, &frame, at, rows[at])));
        // The spaces are outside the keyed rows: while it scrolls, iced
        // gives a row's state to its neighbour, and a space has none.
        let list = column![space(top), keyed_column(list), space(all - top - shown)];
        let send = wrap(id, self.serial);
        scrollable(list)
            .id(diff_id(id))
            .on_scroll(move |view| {
                send(ScreenMessage::Scrolled(
                    view.absolute_offset().y,
                    view.bounds().height,
                ))
            })
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }

    fn row(&self, id: u64, frame: &Frame, at: usize, row: Row) -> Element<'_, Message> {
        let here = at == self.page.cursor;
        let height = row.rows as f32 * ROW;
        let drawn: Element<'_, Message> = match row.item {
            Item::Line(left, right) => match self.splits() {
                true => row![
                    self.side(frame, left, false, height),
                    style::vline(),
                    self.side(frame, right, true, height)
                ]
                .into(),
                false => self.line(frame, left, right, height),
            },
            Item::Open(old, new) => {
                let path = self.entry().map(|entry| entry.file.path.as_str());
                let whole = path.and_then(|path| self.wholes.get(path));
                let text = whole.and_then(|lines| lines.get(new as usize - 1));
                let text = text.map_or("", String::as_str);
                let numbers = match self.splits() {
                    true => vec![Some(new)],
                    false => vec![Some(old), Some(new)],
                };
                line(frame, &numbers, Sign::Same, Fill::Plain, text, None, height)
            }
            Item::Fold(gap) => self.fold(gap),
            Item::Read(hunks) => {
                let words = match hunks {
                    1 => String::from("1 part you have read is hidden"),
                    _ => format!("{hunks} parts you have read are hidden"),
                };
                fold(words, "")
            }
            Item::Remark(at) => self.remark(at),
        };
        let bar = container(Space::new())
            .width(look::BAR)
            .height(height)
            .style(look::bar(here));
        let drawn = container(drawn)
            .width(Length::Fill)
            .height(height)
            .clip(true);
        mouse_area(row![bar, drawn])
            .on_press(self.send(id, ScreenMessage::Press(at)))
            .into()
    }

    /// The unchanged lines before a hunk, or after the last one.
    fn fold(&self, gap: usize) -> Element<'_, Message> {
        match self.page.sheet.hunks.get(gap) {
            Some(hunk) if hunk.gap == 1 => fold("1 unchanged line".into(), &hunk.heading),
            Some(hunk) => fold(format!("{} unchanged lines", hunk.gap), &hunk.heading),
            None => fold(String::from("The rest of the file"), ""),
        }
    }

    fn remark(&self, at: usize) -> Element<'_, Message> {
        let Some(remark) = self.page.remarks.get(at) else {
            return Space::new().into();
        };
        let who = match remark.line {
            Some(_) => remark.who.clone(),
            None => format!("{}, on a line that is gone", remark.who),
        };
        let one = |words: String| {
            let words = text(words).size(size::BODY).wrapping(text::Wrapping::None);
            container(words).height(ROW).center_y(ROW)
        };
        let columns = self.columns().max(20);
        let lines = super::sheet::folded(&remark.text, columns);
        let head = text(who).size(size::META).font(style::ui_strong());
        let said = column![container(head).center_y(ROW)]
            .extend(lines.into_iter().map(|line| one(line).into()));
        container(said)
            .width(Length::Fill)
            .padding(Padding::default().left(super::state::gutter(self.splits()) - look::BAR))
            .style(look::remark)
            .into()
    }

    /// How a line is filled, and its paint when that has arrived.
    fn drawn(&self, at: usize) -> Option<(&Shown, Fill, Option<&paint::Paint>)> {
        let shown = self.page.sheet.lines.get(at)?;
        let fresh = self.fresh();
        let read = shown
            .changed
            .zip(fresh)
            .is_some_and(|(at, fresh)| fresh.get(at) == Some(&false));
        let fill = match shown.sign {
            Sign::Same => Fill::Plain,
            _ if read => Fill::Read,
            Sign::Added => Fill::Added,
            Sign::Removed => Fill::Removed,
        };
        let paints = self.entry().and_then(|it| self.paints.get(&it.file.path));
        Some((shown, fill, paints.and_then(|paints| paints.get(at))))
    }

    fn line(
        &self,
        frame: &Frame,
        left: Option<usize>,
        right: Option<usize>,
        height: f32,
    ) -> Element<'_, Message> {
        let Some((shown, fill, paint)) = right.or(left).and_then(|at| self.drawn(at)) else {
            return Space::new().into();
        };
        let numbers = [shown.old, shown.new];
        let text = shown.text.as_str();
        line(frame, &numbers, shown.sign, fill, text, paint, height)
    }

    /// One version of a line, when two are side by side.
    fn side(
        &self,
        frame: &Frame,
        at: Option<usize>,
        new: bool,
        height: f32,
    ) -> Element<'_, Message> {
        let Some((shown, fill, paint)) = at.and_then(|at| self.drawn(at)) else {
            return container(Space::new())
                .width(Length::Fill)
                .height(height)
                .style(look::line(Fill::Nothing))
                .into();
        };
        let number = [if new { shown.new } else { shown.old }];
        let text = shown.text.as_str();
        line(frame, &number, shown.sign, fill, text, paint, height)
    }
}

/// A row that stands for lines that are not shown.
fn fold<'a>(words: String, heading: &'a str) -> Element<'a, Message> {
    let heading = text(heading)
        .size(size::META)
        .font(style::mono())
        .style(style::muted)
        .wrapping(text::Wrapping::None);
    let line = row![quiet(words), heading].spacing(space::XL);
    container(line)
        .padding(Padding::default().left(look::NUMBER))
        .width(Length::Fill)
        .center_y(ROW)
        .style(look::fold)
        .into()
}

/// A line: its numbers, its sign and its text, which may take more rows.
fn line<'a>(
    frame: &Frame,
    numbers: &[Option<u32>],
    sign: Sign,
    fill: Fill,
    words: &'a str,
    paint: Option<&paint::Paint>,
    height: f32,
) -> Element<'a, Message> {
    let mut line = iced::widget::Row::new();
    for number in numbers {
        let written = number.map(|number| number.to_string()).unwrap_or_default();
        let number = text(written)
            .size(size::META)
            .font(style::mono())
            .style(style::muted);
        line = line.push(
            container(number)
                .width(look::NUMBER)
                .height(ROW)
                .align_x(iced::Right)
                .align_y(iced::Center),
        );
    }
    let (mark, tone) = match sign {
        Sign::Same => ("", Tone::Muted),
        Sign::Added => ("+", Tone::Ok),
        Sign::Removed => ("-", Tone::Bad),
    };
    let mark = text(mark)
        .size(size::MONO)
        .font(style::mono())
        .style(style::toned(tone));
    line = line.push(
        container(mark)
            .width(look::SIGN)
            .height(ROW)
            .align_x(iced::Center)
            .align_y(iced::Center),
    );
    let pieces = cut(words, frame.columns);
    let rows = pieces
        .into_iter()
        .map(|piece| piece_of(frame, fill, words, piece, paint));
    container(line.push(Column::with_children(rows)))
        .width(Length::Fill)
        .height(height)
        .style(look::line(fill))
        .into()
}

/// One row of a line's text, in its colours.
fn piece_of<'a>(
    frame: &Frame,
    fill: Fill,
    words: &'a str,
    piece: Range<usize>,
    paint: Option<&paint::Paint>,
) -> Element<'a, Message> {
    let spans: Vec<iced::widget::text::Span<'a, ()>> = paint::pieces(piece, paint)
        .into_iter()
        .map(|(range, part, changed)| {
            let behind = changed.then(|| look::word(frame.mode, fill));
            span(&words[range])
                .color(frame.inks.get(part))
                .background_maybe(behind)
        })
        .collect();
    let drawn = rich_text(spans)
        .size(size::MONO)
        .font(style::mono())
        .line_height(iced::Pixels(ROW))
        .wrapping(text::Wrapping::None);
    container(drawn).height(ROW).into()
}
