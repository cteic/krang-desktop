//! How a diff is drawn: the fill behind an added and a removed line, the
//! stronger fill behind the words that changed, and the syntax colours.
//!
//! Green and red mean added and removed here, so no syntax colour is
//! either: a red name on a red line says nothing.

use iced::widget::container;
use iced::{Background, Color, Theme};

use super::tokens::{Mode, Tokens, mix, readable, tokens};

/// One row of a diff. Every row is this high, so what is on screen is
/// found without laying out the rest.
pub const ROW: f32 = 20.0;
/// The width of one character of the data face, as a share of its size.
pub const ADVANCE: f32 = 0.6;
/// The column a line number is in: five digits of `META`.
pub const NUMBER: f32 = 40.0;
/// The bar at a line's start that marks the line the keys act on.
pub const BAR: f32 = 4.0;
/// The column of the plus or minus sign.
pub const SIGN: f32 = 16.0;
/// The list of files beside the diff, and a row in it.
pub const FILES: f32 = 248.0;
pub const FILE_ROW: f32 = 42.0;
/// A pane narrower than this shows the files or the diff, not both.
pub const NARROW: f32 = 700.0;
/// The fewest characters a side holds for a diff to open side by side.
pub const SIDE_COLUMNS: usize = 50;
/// The box a note is typed in.
pub const NOTE: f32 = 76.0;
/// The widest the screens that are read as a page are set.
pub const PAGE: f32 = 720.0;

/// What a line is, for its fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Plain,
    Added,
    Removed,
    /// A changed line that was read before, when only what is new shows.
    Read,
    /// One side has no line here: the other side's is longer.
    Nothing,
}

/// What a part of a line is to the syntax highlighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Plain,
    Comment,
    Keyword,
    Text,
    Number,
    Function,
    Type,
}

const PARTS: [Part; 7] = [
    Part::Plain,
    Part::Comment,
    Part::Keyword,
    Part::Text,
    Part::Number,
    Part::Function,
    Part::Type,
];

/// The theme a diff is highlighted with. It is only read, never drawn:
/// [`part`] turns its colours into parts, and the parts are drawn in the
/// window's own colours, so one pass serves every theme.
pub const SYNTAX: iced::highlighter::Theme = iced::highlighter::Theme::Base16Ocean;

/// The part a colour of [`SYNTAX`] stands for. Base16 gives each of its
/// colours a meaning.
pub fn part(color: Option<Color>) -> Part {
    let Some(color) = color else {
        return Part::Plain;
    };
    match color.into_rgba8() {
        [0x65, 0x73, 0x7e, _] => Part::Comment,
        [0xb4, 0x8e, 0xad, _] => Part::Keyword,
        [0xa3, 0xbe, 0x8c, _] => Part::Text,
        [0xd0, 0x87, 0x70, _] => Part::Number,
        [0x8f, 0xa1, 0xb3, _] => Part::Function,
        [0xeb, 0xcb, 0x8b, _] | [0x96, 0xb5, 0xb4, _] => Part::Type,
        _ => Part::Plain,
    }
}

/// The fill behind a line, and the one behind its changed words.
fn fills(fill: Fill, tokens: &Tokens) -> (Option<Color>, Color) {
    let word = |soft: Color, strong: Color| mix(soft, strong, 0.26);
    match fill {
        Fill::Plain => (None, tokens.paper),
        Fill::Added => (Some(tokens.ok_soft), word(tokens.ok_soft, tokens.ok)),
        Fill::Removed => (Some(tokens.bad_soft), word(tokens.bad_soft, tokens.bad)),
        Fill::Read => (Some(mix(tokens.paper, tokens.line, 0.35)), tokens.line),
        Fill::Nothing => (Some(mix(tokens.paper, tokens.line, 0.5)), tokens.line),
    }
}

/// Every surface a line's text is drawn on.
fn surfaces(tokens: &Tokens) -> Vec<Color> {
    let mut surfaces = vec![tokens.paper, tokens.recess];
    for fill in [Fill::Added, Fill::Removed, Fill::Read] {
        let (line, word) = fills(fill, tokens);
        surfaces.extend(line);
        surfaces.push(word);
    }
    surfaces
}

/// The colour of each part, readable on every surface of a diff.
#[derive(Debug, Clone, Copy)]
pub struct Inks([Color; PARTS.len()]);

impl Inks {
    pub fn of(mode: Mode) -> Self {
        Self::from(mode.tokens())
    }

    fn from(tokens: &Tokens) -> Self {
        let surfaces = surfaces(tokens);
        Self(PARTS.map(|part| {
            let wanted = match part {
                Part::Plain => tokens.ink,
                Part::Comment => tokens.muted,
                Part::Keyword => tokens.accent,
                Part::Text => tokens.wait,
                Part::Number | Part::Type => tokens.terminal.ansi[6],
                Part::Function => tokens.terminal.ansi[4],
            };
            let onto = |ink, surface: &Color| readable(ink, *surface, tokens.ink, 4.5);
            surfaces.iter().fold(wanted, onto)
        }))
    }

    pub fn get(&self, part: Part) -> Color {
        let at = PARTS.iter().position(|known| *known == part);
        self.0[at.unwrap_or(0)]
    }
}

/// Behind the words of a line that changed.
pub fn word(mode: Mode, fill: Fill) -> Color {
    fills(fill, mode.tokens()).1
}

fn filled(color: Option<Color>) -> container::Style {
    container::Style {
        background: color.map(Background::Color),
        ..container::Style::default()
    }
}

pub fn line(fill: Fill) -> impl Fn(&Theme) -> container::Style {
    move |theme| filled(fills(fill, tokens(theme)).0)
}

/// The bar at a line's start. The line the keys act on has the accent.
pub fn bar(here: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| filled(here.then(|| tokens(theme).accent))
}

/// A row that stands for lines that are not shown.
pub fn fold(theme: &Theme) -> container::Style {
    filled(Some(tokens(theme).recess))
}

/// A remark under a line: a thread, or a note of the person's own. It has
/// no hue: beside a diff, a hue would mean added or removed.
pub fn remark(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style {
        text_color: Some(tokens.ink),
        ..filled(Some(mix(tokens.paper, tokens.line, 0.8)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tokens::{contrast, tests::families};
    use super::*;

    #[test]
    fn every_part_and_number_reads_on_every_surface_of_a_diff() {
        for tokens in families() {
            let inks = Inks::from(&tokens);
            for surface in surfaces(&tokens) {
                for part in PARTS {
                    let ratio = contrast(inks.get(part), surface);
                    assert!(ratio >= 4.5, "{part:?} {ratio:.2} on {surface:?}");
                }
            }
            for fill in [Fill::Plain, Fill::Added, Fill::Removed, Fill::Read] {
                let behind = fills(fill, &tokens).0.unwrap_or(tokens.paper);
                // Line numbers, and the sign.
                assert!(contrast(tokens.muted, behind) >= 4.5, "{fill:?}");
            }
            assert!(contrast(tokens.ok, tokens.ok_soft) >= 4.5);
            assert!(contrast(tokens.bad, tokens.bad_soft) >= 4.5);
            assert!(contrast(tokens.muted, tokens.recess) >= 4.5);
            let remark = mix(tokens.paper, tokens.line, 0.8);
            assert!(contrast(tokens.ink, remark) >= 4.5);
        }
    }

    #[test]
    fn changed_words_stand_out_from_their_line() {
        for tokens in families() {
            for fill in [Fill::Added, Fill::Removed] {
                let (line, word) = fills(fill, &tokens);
                let ratio = line.map_or(0.0, |line| contrast(line, word));
                assert!(ratio >= 1.25, "{fill:?} {ratio:.2}");
            }
        }
    }

    #[test]
    fn the_highlighters_colours_name_their_parts() {
        use iced::advanced::text::Highlighter as _;
        let mut highlighter = iced::highlighter::Highlighter::new(&iced::highlighter::Settings {
            theme: SYNTAX,
            token: String::from("rs"),
        });
        let line = "let a = \"x\"; // why";
        let parts: Vec<(&str, Part)> = highlighter
            .highlight_line(line)
            .map(|(range, found)| (&line[range], part(found.color())))
            .collect();
        for (words, wanted) in [
            ("let", Part::Keyword),
            ("x", Part::Text),
            (" why", Part::Comment),
        ] {
            assert!(parts.contains(&(words, wanted)), "{words}: {parts:?}");
        }
    }
}
