//! The pointer of a tour, the ring where it clicks, and the name of a key
//! as it is pressed. They are drawn in a recording only, for the person who
//! watches it.

use std::sync::OnceLock;

use iced::advanced::image::{self, Handle, Renderer as _};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::text::{self, Renderer as _, Text};
use iced::{Background, Border, Color, Pixels, Point, Rectangle, Renderer, Size, Theme, border};

use super::Director;
use crate::style;

/// The arrow's corners, in points from its tip.
const ARROW: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.0, 17.0),
    (4.0, 13.4),
    (6.6, 19.4),
    (9.4, 18.2),
    (6.8, 12.4),
    (12.2, 12.4),
];
/// The room around the arrow for its white edge, and the edge's width.
const ROOM: f32 = 2.0;
const EDGE: f32 = 1.3;
const BOX: Size = Size::new(17.0, 24.0);
/// Pixels of the picture to a point, and samples across each pixel.
const FINE: usize = 4;
const SAMPLES: usize = 3;
/// How long the ring grows, and how long a key's name stays, in ticks.
const RING: u32 = 7;

/// How far a point is inside the arrow: below zero is outside it.
fn depth(x: f32, y: f32) -> f32 {
    let mut inside = false;
    let mut near = f32::MAX;
    for (at, &(ax, ay)) in ARROW.iter().enumerate() {
        let (bx, by) = ARROW[(at + 1) % ARROW.len()];
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            inside = !inside;
        }
        let (dx, dy) = (bx - ax, by - ay);
        let along = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy);
        let along = along.clamp(0.0, 1.0);
        near = near.min((x - ax - along * dx).hypot(y - ay - along * dy));
    }
    if inside { near } else { -near }
}

/// A black arrow with a white edge, as the system's own is.
fn arrow() -> &'static Handle {
    static ARROW: OnceLock<Handle> = OnceLock::new();
    ARROW.get_or_init(|| {
        let (width, height) = (BOX.width as usize * FINE, BOX.height as usize * FINE);
        let step = 1.0 / (FINE * SAMPLES) as f32;
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let (mut dark, mut seen) = (0, 0);
                for sample in 0..SAMPLES * SAMPLES {
                    let across = (x * SAMPLES + sample % SAMPLES) as f32 * step;
                    let down = (y * SAMPLES + sample / SAMPLES) as f32 * step;
                    let depth = depth(across - ROOM, down - ROOM);
                    seen += usize::from(depth > -EDGE);
                    dark += usize::from(depth > 0.0);
                }
                let all = SAMPLES * SAMPLES;
                let white = 255 - (255 * dark).checked_div(seen).unwrap_or(0);
                let white = u8::try_from(white).unwrap_or(0);
                let alpha = u8::try_from(255 * seen / all).unwrap_or(0);
                pixels.extend([white, white, white, alpha]);
            }
        }
        Handle::from_rgba(width as u32, height as u32, pixels)
    })
}

pub fn draw(renderer: &mut Renderer, theme: &Theme, director: &Director, window: Rectangle) {
    let tokens = style::tokens(theme);
    let at = director.pointer;
    if let Some(age) = director.since_press().filter(|age| *age < RING) {
        let grown = (age as f32 + 1.0) / RING as f32;
        let radius = 8.0 + 14.0 * grown;
        let faded = |colour: Color, most: f32| Color {
            a: most * (1.0 - grown),
            ..colour
        };
        let ring = Quad {
            bounds: Rectangle::new(
                Point::new(at.x - radius, at.y - radius),
                Size::new(radius * 2.0, radius * 2.0),
            ),
            border: Border {
                color: faded(tokens.accent, 1.0),
                width: 2.0,
                radius: border::radius(radius),
            },
            ..Quad::default()
        };
        renderer.fill_quad(ring, Background::Color(faded(tokens.accent, 0.35)));
    }
    if let Some(key) = director.key_shown() {
        name(renderer, theme, key, window);
    }
    let bounds = Rectangle::new(Point::new(at.x - ROOM, at.y - ROOM), BOX);
    renderer.draw_image(image::Image::new(arrow().clone()), bounds, window);
}

/// The key's name on a plate near the bottom of the window.
fn name(renderer: &mut Renderer, theme: &Theme, key: &str, window: Rectangle) {
    let tokens = style::tokens(theme);
    let size = Size::new(34.0 + 13.0 * key.chars().count() as f32, 44.0);
    let plate = Rectangle::new(
        Point::new(
            window.center_x() - size.width / 2.0,
            window.height - size.height - 56.0,
        ),
        size,
    );
    let quad = Quad {
        bounds: plate,
        border: Border {
            color: tokens.accent,
            width: 1.0,
            radius: border::radius(10.0),
        },
        ..Quad::default()
    };
    renderer.fill_quad(quad, Background::Color(tokens.ink));
    let words = Text {
        content: key.to_string(),
        bounds: size,
        size: Pixels(20.0),
        line_height: text::LineHeight::default(),
        font: style::ui_strong(),
        align_x: text::Alignment::Center,
        align_y: iced::alignment::Vertical::Center,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    };
    renderer.fill_text(words, plate.center(), tokens.bg, window);
}

#[cfg(test)]
mod tests {
    use super::depth;

    #[test]
    fn the_arrow_is_dark_inside_its_corners_and_clear_outside() {
        assert!(depth(2.0, 8.0) > 1.0);
        assert!(depth(8.0, 2.0) < -2.0, "right of the slope");
        assert!(depth(-1.0, 8.0) < -0.9, "left of the straight side");
    }
}
