//! An unseen layer over the live picture. It says how tall the picture is
//! drawn.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse};
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme};

pub struct TouchArea<'a, Message> {
    /// The device's screen, whose shape the picture keeps.
    screen: (u32, u32),
    on_height: Box<dyn Fn(f32) -> Message + 'a>,
}

impl<'a, Message> TouchArea<'a, Message> {
    pub fn new(screen: (u32, u32), on_height: impl Fn(f32) -> Message + 'a) -> Self {
        Self {
            screen,
            on_height: Box::new(on_height),
        }
    }
}

#[derive(Default)]
struct State {
    height: Option<f32>,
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
        _event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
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
    fn the_picture_keeps_its_shape_in_the_middle() {
        let bounds = Rectangle::new(Point::new(100.0, 50.0), Size::new(600.0, 400.0));
        let picture = fitted((1080, 2160), bounds);
        assert_eq!(
            picture,
            Rectangle::new(Point::new(300.0, 50.0), Size::new(200.0, 400.0))
        );
    }
}
