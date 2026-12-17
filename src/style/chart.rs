//! Chart colours and marks for the usage pane.
//!
//! The series colours are a fixed list in a fixed order, one per agent, so
//! an agent keeps its colour whatever else is on screen. The order was
//! checked for colour-blind separation between neighbours on both papers:
//! worst neighbouring pair 11.8 in light and 10.1 in dark, on a scale where
//! 8 is the target. Four of the light colours are under 3:1 against the
//! paper, so every chart also has its numbers as text.

use iced::widget::{Space, container};
use iced::{Color, Element, Length, Theme, border};

use super::tokens::{mix, tokens};

const fn hex(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const LIGHT: [Color; 7] = [
    hex(0x257de0),
    hex(0xf47230),
    hex(0x00b894),
    hex(0xf2a600),
    hex(0xee7fac),
    hex(0x008a17),
    hex(0x6a4ce2),
];

const DARK: [Color; 7] = [
    hex(0x338ced),
    hex(0xe76624),
    hex(0x00a888),
    hex(0xd28e05),
    hex(0xe24d8b),
    hex(0x0aac23),
    hex(0x9887ef),
];

/// What a mark stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Series {
    /// One of the agents, by its place in `Agent::ALL`.
    Agent(usize),
    /// A project in the graph, by its place in the drawing. One past the
    /// sixth has no colour of its own; its name is always beside the mark.
    Group(usize),
    /// Turns that ran on this Mac, in the local and hosted bar.
    Local,
    /// A row with no agent of its own, and the hosted part of that bar.
    Plain,
    /// The empty part of a meter.
    Track,
}

pub const BAR: f32 = 12.0;
pub const THIN: f32 = 8.0;
/// The widest a day's column is drawn.
pub const COLUMN: f32 = 24.0;
pub const PLOT: f32 = 132.0;
pub const SWATCH: f32 = 10.0;
/// The gap, in the paper's colour, between marks that touch.
pub const GAP: f32 = 2.0;
const END: f32 = 4.0;

pub fn colour(theme: &Theme, series: Series) -> Color {
    let tokens = tokens(theme);
    let set = if theme.extended_palette().is_dark {
        &DARK
    } else {
        &LIGHT
    };
    match series {
        Series::Agent(slot) => set[slot.min(5)],
        Series::Group(slot) if slot < 6 => set[slot],
        Series::Local => set[6],
        Series::Plain | Series::Group(_) => mix(tokens.muted, tokens.paper, 0.35),
        Series::Track => tokens.line,
    }
}

/// Which corners of a mark are rounded: the end the data grows towards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Top,
    Right,
    All,
    None,
}

/// One filled mark.
pub fn mark<'a, Message: 'a>(
    series: Series,
    width: impl Into<Length>,
    height: impl Into<Length>,
    end: End,
) -> Element<'a, Message> {
    let radius = match end {
        End::Top => border::top(END),
        End::Right => border::right(END),
        End::All => border::radius(END),
        End::None => border::radius(0),
    };
    container(Space::new())
        .width(width)
        .height(height)
        .style(move |theme| {
            container::Style::default()
                .background(colour(theme, series))
                .border(border::rounded(radius))
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::super::tokens::{Mode, contrast};
    use super::*;

    #[test]
    fn every_series_colour_shows_on_its_paper() {
        for mode in [Mode::Dark, Mode::Light] {
            let theme = mode.theme();
            let paper = tokens(&theme).paper;
            let agents = (0..6).map(Series::Agent);
            for series in agents.chain([Series::Local, Series::Plain]) {
                let ratio = contrast(colour(&theme, series), paper);
                // Light yellow is the lowest at 2.0. The numbers beside each
                // chart carry what the colour cannot.
                assert!(ratio >= 1.9, "{series:?} in {} is {ratio}", mode.name());
            }
            let (first, second) = (Series::Agent(0), Series::Agent(1));
            assert_ne!(colour(&theme, first), colour(&theme, second));
        }
    }
}
