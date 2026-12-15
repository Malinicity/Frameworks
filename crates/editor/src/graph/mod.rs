mod gesture;
mod paint;

use crate::studio::Message;
use iced::advanced::widget::tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, mouse};
use std::cell::RefCell;
use visual::graph::{Graph, NodeId, Revision};

pub struct GraphView<'a> {
    pub graph: &'a Graph,
    pub revision: Revision,
    pub selected: Option<NodeId>,
}

#[derive(Default)]
struct State {
    gesture: gesture::Interaction,
    paint: RefCell<paint::Scene>,
}

impl Widget<Message, Theme, Renderer> for GraphView<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut tree::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut tree::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        state
            .gesture
            .update(self, event, layout.bounds(), cursor, shell);
    }

    fn draw(
        &self,
        tree: &tree::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        if let Some(clip) = layout.bounds().intersection(viewport) {
            state.paint.borrow_mut().draw(
                self,
                &state.gesture,
                renderer,
                layout.bounds(),
                clip,
                cursor,
            );
        }
    }
}

impl<'a> From<GraphView<'a>> for Element<'a, Message> {
    fn from(view: GraphView<'a>) -> Self {
        Self::new(view)
    }
}
