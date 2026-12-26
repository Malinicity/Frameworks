//! A part of the interface that takes no part and keeps its state: out of
//! sight, the Workspace behind the hub with the pan and zoom of its canvas and
//! Home behind the form of a new project; in sight, Home behind the dialog of a
//! step, with the control that had the keyboard.

use crate::studio::Message;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Layout, Widget, layout, mouse, renderer};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme};

/// `inner` in front, or only kept: then it is not drawn, takes no event and no
/// operation reaches it. Either way the widget tree is that of `inner`.
pub(super) fn kept(inner: Element<'_, Message>, shown: bool) -> Element<'_, Message> {
    if shown {
        inner
    } else {
        Element::new(Parked(inner, false))
    }
}

/// `inner` seen behind a dialog: drawn, and reached by neither the pointer nor
/// the keyboard.
pub(super) fn behind(inner: Element<'_, Message>) -> Element<'_, Message> {
    Element::new(Parked(inner, true))
}

/// The part and whether it is drawn.
struct Parked<'a>(Element<'a, Message>, bool);

impl Widget<Message, Theme, Renderer> for Parked<'_> {
    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.0.as_widget().size_hint()
    }

    // Laid out all the same: the base of a stack gives the stack its size.
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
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
        if self.1 {
            // Nothing in it looks hovered.
            let away = mouse::Cursor::Unavailable;
            self.0
                .as_widget()
                .draw(tree, renderer, theme, style, layout, away, viewport);
        }
    }
}
