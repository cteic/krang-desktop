//! An unseen layer over the live picture. It says how tall the picture is
//! drawn, and turns presses, drags and the wheel into touches.

use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse};
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme};

use crate::preview::touch::Gesture;

/// A press that moves less than this many points is a tap.
const STILL: f32 = 6.0;
/// The wheel turns into one swipe each time it has moved this far.
const WHEEL_STEP: f32 = 48.0;
/// How long a finger takes over the swipe a wheel makes.
const WHEEL_MS: u32 = 120;

pub struct TouchArea<'a, Message> {
    /// The device's screen, whose shape the picture keeps.
    screen: (u32, u32),
    on_height: Box<dyn Fn(f32) -> Message + 'a>,
    on_touch: Option<Box<dyn Fn(Gesture) -> Message + 'a>>,
}

impl<'a, Message> TouchArea<'a, Message> {
    pub fn new(screen: (u32, u32), on_height: impl Fn(f32) -> Message + 'a) -> Self {
        Self {
            screen,
            on_height: Box::new(on_height),
            on_touch: None,
        }
    }

    /// Without this the layer lets every press through.
    pub fn on_touch(mut self, on_touch: impl Fn(Gesture) -> Message + 'a) -> Self {
        self.on_touch = Some(Box::new(on_touch));
        self
    }
}

#[derive(Default)]
struct State {
    height: Option<f32>,
    pressed: Option<(Point, Instant)>,
    wheel: f32,
}

/// Where a picture of this shape is drawn when it is fitted into `bounds`.
fn fitted(screen: (u32, u32), bounds: Rectangle) -> Rectangle {
    let (width, height) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
    let scale = (bounds.width / width).min(bounds.height / height);
    let size = Size::new(width * scale, height * scale);
    Rectangle::new(
        Point::new(
            bounds.center_x() - size.width / 2.0,
            bounds.center_y() - size.height / 2.0,
        ),
        size,
    )
}

/// A point of the window as a place on the picture, from 0 to 1.
fn place(point: Point, picture: Rectangle) -> (f32, f32) {
    (
        ((point.x - picture.x) / picture.width).clamp(0.0, 1.0),
        ((point.y - picture.y) / picture.height).clamp(0.0, 1.0),
    )
}

/// What a press at one point and a release at another was.
fn gesture(from: Point, to: Point, held: Duration, picture: Rectangle) -> Gesture {
    if from.distance(to) < STILL {
        return Gesture::Tap(place(from, picture));
    }
    Gesture::Drag {
        from: place(from, picture),
        to: place(to, picture),
        ms: held.as_millis().min(2000) as u32,
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for TouchArea<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let picture = fitted(self.screen, layout.bounds());
        if state.height != Some(picture.height) {
            state.height = Some(picture.height);
            shell.publish((self.on_height)(picture.height));
            // See `probe`: without another frame the message would wait.
            shell.request_redraw();
        }
        let (Some(on_touch), Event::Mouse(event)) = (&self.on_touch, event) else {
            return;
        };
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                if let Some(at) = cursor.position_over(picture) {
                    state.pressed = Some((at, Instant::now()));
                    shell.capture_event();
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                if let Some((from, since)) = state.pressed.take() {
                    let to = cursor.position().unwrap_or(from);
                    shell.publish(on_touch(gesture(from, to, since.elapsed(), picture)));
                }
            }
            mouse::Event::WheelScrolled { delta } => {
                let Some(at) = cursor.position_over(picture) else {
                    return;
                };
                state.wheel += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * WHEEL_STEP,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                if state.wheel.abs() >= WHEEL_STEP {
                    let to = Point::new(at.x, at.y + state.wheel);
                    state.wheel = 0.0;
                    shell.publish(on_touch(Gesture::Drag {
                        from: place(at, picture),
                        to: place(to, picture),
                        ms: WHEEL_MS,
                    }));
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        match self.on_touch.is_some() && cursor.is_over(fitted(self.screen, layout.bounds())) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

impl<'a, Message: 'a> From<TouchArea<'a, Message>> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(area: TouchArea<'a, Message>) -> Self {
        Element::new(area)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_placed_on_the_picture_and_not_on_the_space_beside_it() {
        let bounds = Rectangle::new(Point::new(100.0, 50.0), Size::new(600.0, 400.0));
        let picture = fitted((1080, 2160), bounds);
        assert_eq!(
            picture,
            Rectangle::new(Point::new(300.0, 50.0), Size::new(200.0, 400.0))
        );
        let (at, near) = (Point::new(350.0, 250.0), Point::new(352.0, 252.0));
        let held = Duration::from_millis(90);
        assert_eq!(gesture(at, near, held, picture), Gesture::Tap((0.25, 0.5)));
        assert_eq!(
            gesture(at, Point::new(350.0, 0.0), held, picture),
            Gesture::Drag {
                from: (0.25, 0.5),
                to: (0.25, 0.0),
                ms: 90
            }
        );
    }
}
