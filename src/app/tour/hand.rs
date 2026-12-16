//! What a tour's hand needs: where words are, how a pointer moves, and what a
//! key sends.

use iced::keyboard::{self, Key, Modifiers, key};
use iced::{Event, Point, Rectangle};

use super::script::Place;

/// Words in the window, and where they are seen.
#[derive(Debug, Clone)]
pub struct Label {
    pub words: String,
    pub bounds: Rectangle,
}

/// Slow at both ends, as a hand is.
pub fn eased(at: f32) -> f32 {
    at * at * (3.0 - 2.0 * at)
}

pub fn pressed(key: Key, modifiers: Modifiers, text: Option<String>) -> Vec<Event> {
    let physical_key = key::Physical::Unidentified(key::NativeCode::Unidentified);
    let location = keyboard::Location::Standard;
    let press = keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key.clone(),
        physical_key,
        location,
        modifiers,
        text: text.map(Into::into),
        repeat: false,
    };
    let release = keyboard::Event::KeyReleased {
        key: key.clone(),
        modified_key: key,
        physical_key,
        location,
        modifiers,
    };
    let held = |modifiers| keyboard::Event::ModifiersChanged(modifiers);
    let events = [held(modifiers), press, release, held(Modifiers::empty())];
    events.map(Event::Keyboard).to_vec()
}

/// Where a place is. Words that are the whole of a label come before words
/// that only start one, and those before words inside one.
pub fn found(place: &Place, labels: &[Label]) -> Option<Point> {
    let (words, nth, offset) = match place {
        Place::At(point) => return Some(*point),
        Place::Words { words, nth, offset } => (words.as_str(), *nth, *offset),
    };
    let fits: [fn(&str, &str) -> bool; 3] = [
        |label, words| label == words,
        |label, words| label.starts_with(words),
        |label, words| label.contains(words),
    ];
    let bounds = fits.iter().find_map(|fits| {
        let mut same = labels.iter().filter(|label| fits(&label.words, words));
        same.nth(nth - 1).map(|label| label.bounds)
    })?;
    Some(match offset {
        Some(offset) => bounds.position() + offset,
        None => bounds.center(),
    })
}
