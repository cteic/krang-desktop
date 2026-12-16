//! What a tour puts around the window: a pointer of its own, and the hand
//! that moves it.
//!
//! The clicks and keys of a tour are events given to the widgets that are
//! really there, at the place the pointer is drawn. A widget that has moved
//! or gone is not pressed, so a recording cannot show what the app would
//! not do. The person's own mouse and keyboard are kept out while it runs.
//!
//! The picture is taken here too, at the end of drawing. A screenshot asked
//! for later comes after the window is laid out again, and by then the
//! renderer has lost the text of every editor.

use std::cell::RefCell;
use std::rc::Rc;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Headless, Renderer as _};
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{Id, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Overlay, Shell, mouse, overlay};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};

use super::super::selftest::Step;
use super::hand::Label;
use super::{Director, Message, pointer};

pub struct Stage<'a> {
    content: Element<'a, Message>,
    director: Rc<RefCell<Director>>,
}

pub fn stage<'a>(
    content: Element<'a, Message>,
    director: Rc<RefCell<Director>>,
) -> Element<'a, Message> {
    Element::new(Stage { content, director })
}

/// Reads the words in the window and where each is seen. Words that are
/// scrolled out of their box are left out.
struct Read {
    found: Vec<Label>,
    view: Rectangle,
    moved: Vector,
    /// The view inside a box that scrolls, for what it holds and no more.
    inside: Option<(Rectangle, Vector)>,
}

impl Operation for Read {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let outside = (self.view, self.moved);
        (self.view, self.moved) = self.inside.take().unwrap_or(outside);
        operate(self);
        (self.view, self.moved) = outside;
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        let view = self.view.intersection(&(bounds + self.moved));
        self.inside = Some((view.unwrap_or_default(), self.moved - translation));
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        if let Some(bounds) = self.view.intersection(&(bounds + self.moved)) {
            self.found.push(Label {
                words: text.to_string(),
                bounds,
            });
        }
    }
}

impl Stage<'_> {
    fn read(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> Vec<Label> {
        let mut read = Read {
            found: Vec::new(),
            view: layout.bounds(),
            moved: Vector::ZERO,
            inside: None,
        };
        let content = self.content.as_widget_mut();
        content.operate(tree, layout, renderer, &mut read);
        read.found
    }

    /// Gives one event to the window as iced gives the person's: to what is
    /// open over it first, and then to what is under that.
    #[allow(clippy::too_many_arguments)]
    fn give(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> iced::event::Status {
        let cursor = self.director.borrow().cursor();
        let mut messages = Vec::new();
        let mut inner = Shell::new(&mut messages);
        let content = self.content.as_widget_mut();
        let mut covered = false;
        if let Some(over) = content.overlay(tree, layout, renderer, viewport, Vector::ZERO) {
            let mut over = overlay::Nested::new(over);
            let node = over.layout(renderer, viewport.size());
            let place = Layout::new(&node);
            over.update(event, place, cursor, renderer, clipboard, &mut inner);
            let on = over.mouse_interaction(place, cursor, renderer);
            covered = on != mouse::Interaction::None;
        }
        self.director.borrow_mut().covered = covered;
        if !inner.is_event_captured() {
            let under = self.director.borrow().cursor_under();
            content.update(
                tree, event, layout, under, renderer, clipboard, &mut inner, viewport,
            );
        }
        let status = inner.event_status();
        shell.merge(inner, |message| message);
        status
    }
}

impl Widget<Message, Theme, Renderer> for Stage<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let content = self.content.as_widget_mut();
        content.operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if persons(event) {
            return;
        }
        let under = self.director.borrow().cursor_under();
        let content = self.content.as_widget_mut();
        content.update(
            tree, event, layout, under, renderer, clipboard, shell, viewport,
        );
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        if self.director.borrow_mut().is_due(*now) {
            let labels = self.read(tree, layout, renderer);
            let events = self.director.borrow_mut().tick(&labels, *now);
            for event in events {
                let status = self.give(tree, &event, layout, renderer, clipboard, shell, viewport);
                shell.publish(Message::SelfTest(Step::Heard(event, status)));
            }
            for step in self.director.borrow_mut().said.drain(..) {
                shell.publish(Message::SelfTest(step));
            }
        }
        shell.request_redraw_at(self.director.borrow().next());
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let under = self.director.borrow().cursor_under();
        let content = self.content.as_widget();
        content.draw(tree, renderer, theme, style, layout, under, viewport);
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        let content = self.content.as_widget_mut();
        Some(overlay::Element::new(Box::new(Curtain {
            over: content.overlay(tree, layout, renderer, viewport, translation),
            director: self.director.clone(),
        })))
    }
}

/// Whether an event is the person's own: none of them reaches the window.
fn persons(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(_)
            | Event::Keyboard(_)
            | Event::Touch(_)
            | Event::InputMethod(_)
            | Event::Window(window::Event::Focused | window::Event::Unfocused)
    )
}

/// What the app has open over the window, then the pointer, then the camera.
struct Curtain<'a> {
    over: Option<overlay::Element<'a, Message, Theme, Renderer>>,
    director: Rc<RefCell<Director>>,
}

impl Overlay<Message, Theme, Renderer> for Curtain<'_> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let over = self.over.as_mut();
        let over = over.map(|over| over.as_overlay_mut().layout(renderer, bounds));
        layout::Node::with_children(bounds, over.into_iter().collect())
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if persons(event) {
            return;
        }
        let cursor = self.director.borrow().cursor();
        if let Some((over, place)) = self.over.as_mut().zip(layout.children().next()) {
            let over = over.as_overlay_mut();
            over.update(event, place, cursor, renderer, clipboard, shell);
        }
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let cursor = self.director.borrow().cursor();
        if let Some((over, place)) = self.over.as_ref().zip(layout.children().next()) {
            let over = over.as_overlay();
            over.draw(renderer, theme, style, place, cursor);
        }
        let bounds = layout.bounds();
        renderer.with_layer(bounds, |renderer| {
            pointer::draw(renderer, theme, &self.director.borrow(), bounds);
        });
        let Some(scale) = self.director.borrow_mut().wants_picture() else {
            return;
        };
        // iced draws an overlay in one layer of its own. The picture is of
        // closed layers, so that one is closed for it and opened again.
        renderer.end_layer();
        let size = Size::new(
            (bounds.width * scale).round() as u32,
            (bounds.height * scale).round() as u32,
        );
        let ground = crate::style::tokens(theme).bg;
        let picture = Headless::screenshot(renderer, size, scale, ground);
        renderer.start_layer(bounds);
        self.director.borrow_mut().keep(size, &picture);
    }
}
