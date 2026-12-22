//! Buttons the keyboard can reach: Tab and Shift+Tab move to them with the
//! fields around them, they wear the focus ring, and Enter or Space presses
//! the one that holds it.

use crate::studio::Message;
use crate::theme;
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::{
    Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, touch,
};
use std::cell::Cell;

thread_local! {
    static WITHIN: Cell<bool> = const { Cell::new(false) };
}

/// Every button built by `build` is one the keyboard can reach.
pub fn reachable<T>(build: impl FnOnce() -> T) -> T {
    let before = WITHIN.replace(true);
    let built = build();
    WITHIN.set(before);
    built
}

/// Wraps a button that is being built, when it is one the keyboard reaches and
/// a press of it does something.
pub(super) fn wrap(button: Element<'_, Message>, press: Option<Message>) -> Element<'_, Message> {
    match press {
        Some(press) if WITHIN.get() => Element::new(Reach {
            inner: button,
            press,
        }),
        _ => button,
    }
}

#[derive(Default)]
struct Held(bool);

impl Focusable for Held {
    fn is_focused(&self) -> bool {
        self.0
    }

    fn focus(&mut self) {
        self.0 = true;
    }

    fn unfocus(&mut self) {
        self.0 = false;
    }
}

struct Reach<'a> {
    inner: Element<'a, Message>,
    press: Message,
}

impl Widget<Message, Theme, Renderer> for Reach<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Held>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Held::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.inner));
    }

    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.inner.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        match tree.children.first_mut() {
            Some(child) => self.inner.as_widget_mut().layout(child, renderer, limits),
            None => layout::Node::new(Size::ZERO),
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<Held>());
        if let Some(child) = tree.children.first_mut() {
            self.inner
                .as_widget_mut()
                .operate(child, layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let held = tree.state.downcast_mut::<Held>();
        match event {
            // The pointer works without a ring, wherever it presses.
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if held.0 =>
            {
                held.0 = false;
                shell.request_redraw();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key @ (Named::Enter | Named::Space | Named::Escape)),
                modifiers,
                repeat: false,
                ..
            }) if held.0 && modifiers.is_empty() && !shell.is_event_captured() => {
                // Escape only lets go: it still closes what it closes.
                if *key == Named::Escape {
                    held.0 = false;
                    shell.request_redraw();
                } else {
                    shell.publish(self.press.clone());
                    shell.capture_event();
                }
            }
            _ => {}
        }
        if let Some(child) = tree.children.first_mut() {
            self.inner.as_widget_mut().update(
                child, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        tree.children
            .first()
            .map_or_else(mouse::Interaction::default, |child| {
                self.inner
                    .as_widget()
                    .mouse_interaction(child, layout, cursor, viewport, renderer)
            })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child) = tree.children.first() else {
            return;
        };
        self.inner
            .as_widget()
            .draw(child, renderer, theme, style, layout, cursor, viewport);
        if tree.state.downcast_ref::<Held>().0 {
            let ring = renderer::Quad {
                bounds: layout.bounds(),
                border: Border {
                    color: theme::colors().text,
                    width: 2.0,
                    radius: 4.0.into(),
                },
                ..renderer::Quad::default()
            };
            renderer::Renderer::fill_quad(renderer, ring, Color::TRANSPARENT);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = tree.children.first_mut()?;
        self.inner
            .as_widget_mut()
            .overlay(child, layout, renderer, viewport, translation)
    }
}
