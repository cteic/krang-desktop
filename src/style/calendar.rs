//! The colours of the calendars in the Calendar and Worklog tabs.
//!
//! Each colour has a shade for light papers and one for dark. The shade is
//! the edge down the side of an event and the dot in the list. The event's
//! fill is a faint wash of it over the paper, under `ink` text. The edge is
//! what sets an event apart from worked hours and planned blocks, which
//! have none, whatever the hue.
//!
//! The first six follow the order of the usage charts, which was checked
//! for colour-blind separation between neighbours. Green is left out: it is
//! the colour of worked hours. Teal, brown and grey take the last places.

use iced::widget::{Space, container};
use iced::{Color, Element, Theme, border};

use super::radius;
use super::tokens::{mix, tokens};
use crate::shell::worklog::looks::Hue;

const fn hex(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// Darker shades, for the light papers.
const LIGHT: [Color; 8] = [
    hex(0x257de0),
    hex(0xc8561a),
    hex(0x6a4ce2),
    hex(0x9a6a00),
    hex(0x00806f),
    hex(0xc2407e),
    hex(0x8b5e3c),
    hex(0x6b6874),
];

/// Lighter shades, for the dark papers.
const DARK: [Color; 8] = [
    hex(0x5aa2f0),
    hex(0xf08a50),
    hex(0x9887ef),
    hex(0xe0b43c),
    hex(0x2fc4a6),
    hex(0xf07ab0),
    hex(0xc79a78),
    hex(0xa39cae),
];

/// How much of the shade is washed over the paper for an event's fill.
const WASH_DARK: f32 = 0.26;
const WASH_LIGHT: f32 = 0.16;

/// The width of the edge down the side of an event.
pub const EDGE: f32 = 3.0;
/// The dot that stands for a calendar in the list.
pub const DOT: f32 = 12.0;

fn at(hue: Hue) -> usize {
    Hue::ALL.iter().position(|known| *known == hue).unwrap_or(0)
}

/// The shade of a calendar's colour on this theme.
pub fn shade(theme: &Theme, hue: Hue) -> Color {
    match theme.extended_palette().is_dark {
        true => DARK[at(hue)],
        false => LIGHT[at(hue)],
    }
}

/// The fill of an event of the calendar.
pub fn wash(theme: &Theme, hue: Hue) -> Color {
    let dark = theme.extended_palette().is_dark;
    let amount = if dark { WASH_DARK } else { WASH_LIGHT };
    mix(tokens(theme).paper, shade(theme, hue), amount)
}

/// The edge down the side of an event.
pub fn edge<'a, Message: 'a>(hue: Hue) -> Element<'a, Message> {
    container(Space::new())
        .width(EDGE)
        .height(iced::Length::Fill)
        .style(move |theme: &Theme| container::Style::default().background(shade(theme, hue)))
        .into()
}

/// A round dot of a calendar's colour.
pub fn dot<'a, Message: 'a>(hue: Hue) -> Element<'a, Message> {
    container(Space::new())
        .width(DOT)
        .height(DOT)
        .style(move |theme: &Theme| {
            container::Style::default()
                .background(shade(theme, hue))
                .border(border::rounded(radius::FULL))
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::super::tokens::{LIGHT as LIGHT_TOKENS, Mode, contrast, tests::families};
    use super::*;

    /// Picks the dark or light shades by the family's paper.
    fn shades(paper: Color) -> (&'static [Color; 8], f32) {
        match contrast(paper, LIGHT_TOKENS.paper) < 2.0 {
            true => (&LIGHT, WASH_LIGHT),
            false => (&DARK, WASH_DARK),
        }
    }

    #[test]
    fn every_calendar_colour_reads_in_every_family() {
        for tokens in families() {
            let (set, amount) = shades(tokens.paper);
            for (index, colour) in set.iter().enumerate() {
                // The edge and the dot are marks, not text: 3:1 is the WCAG
                // 2 level AA floor for a mark beside its background.
                for background in [tokens.paper, tokens.recess] {
                    let ratio = contrast(*colour, background);
                    assert!(ratio >= 3.0, "colour {index} is {ratio}");
                }
                let fill = mix(tokens.paper, *colour, amount);
                let ratio = contrast(tokens.ink, fill);
                assert!(ratio >= 4.5, "text on colour {index} is {ratio}");
            }
        }
    }

    #[test]
    fn each_colour_has_its_own_wash() {
        for mode in [Mode::Dark, Mode::Light] {
            let theme = mode.theme();
            let mut seen: Vec<Color> = Vec::new();
            for hue in Hue::ALL {
                let fill = wash(&theme, hue);
                assert!(!seen.contains(&fill), "{hue:?} twice");
                seen.push(fill);
            }
        }
    }
}
