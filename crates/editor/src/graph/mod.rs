mod arrangement;
mod context;
mod coordinates;
mod frames;
mod geometry;
mod gesture;
mod lit;
mod paint;
mod semantics;
mod shapes;

pub use arrangement::{Arrangement, arrange};
pub use context::{ContextRequest, ContextTarget};
pub use frames::new_frame_rect;
pub use geometry::{bounds as node_bounds, footprint, free_position};
pub use gesture::held::Made;
pub(crate) use lit::Lit;
pub use semantics::PinPress;
#[cfg(test)]
pub use semantics::describe;
pub(crate) use shapes::tint;

use crate::studio::{GraphTab, Message};
use builder::Level;
use iced::advanced::widget::{Id, Operation, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, mouse};
use std::cell::{Cell, RefCell};
use visual::graph::{Graph, Link, NodeId, Position, Revision};

pub const CANVAS_ID: Id = Id::new("frameworks-graph-canvas");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub const fn delta(self, step: i32) -> (i32, i32) {
        match self {
            Self::Left => (-step, 0),
            Self::Right => (step, 0),
            Self::Up => (0, -step),
            Self::Down => (0, step),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CameraAction {
    #[default]
    FrameAll,
    FrameSelection,
    ZoomIn,
    ZoomOut,
    Reset,
    /// Put this place in the middle.
    Center(visual::graph::Position),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CameraRequest {
    pub sequence: u64,
    pub action: CameraAction,
}

/// What the output says of one node, read from its lines as they are.
pub struct Flag<'a> {
    pub node: NodeId,
    /// The worst of them.
    pub level: Level,
    pub said: Vec<&'a str>,
}

/// What a stopped frame holds at an output, shaped once and painted by
/// reference.
pub(crate) struct Bubble {
    pub(crate) document: u128,
    pub(crate) graph: visual::document::GraphId,
    pub(crate) node: NodeId,
    /// The position of the output among those of the node.
    pub(crate) output: usize,
    pub(in crate::graph) caption: paint::trace::Caption,
}

impl Bubble {
    pub(crate) fn new(
        (document, graph, node): (u128, visual::document::GraphId, NodeId),
        output: usize,
        value: String,
    ) -> Self {
        Self {
            document,
            graph,
            node,
            output,
            caption: paint::trace::Caption::new(value),
        }
    }
}

/// The wire the pointer last rested on, which Insert Reroute splits. The menu
/// asks for it with the pointer elsewhere, so it outlives the hover.
#[derive(Clone, Copy, Debug)]
pub struct Pointed {
    pub tab: GraphTab,
    pub revision: Revision,
    pub link: Link,
    pub position: Position,
    /// Whether the pointer is still on it, which the key asks for.
    pub under: bool,
}

pub struct GraphView<'a> {
    pub graph: &'a Graph,
    pub tab: GraphTab,
    pub zoom: &'a Cell<u16>,
    pub snap: bool,
    pub revision: Revision,
    pub selected: &'a [NodeId],
    pub selected_frame: Option<visual::graph::FrameId>,
    pub camera: CameraRequest,
    /// The declarations its nodes refer to, and what tells them from others.
    pub symbols: Option<&'a visual::semantic::Symbols>,
    pub declared: u64,
    pub minimap: bool,
    pub popup_open: bool,
    /// Where the wire under the pointer is kept, for a canvas that edits.
    pub pointed: Option<&'a Cell<Option<Pointed>>>,
    /// Only looked at: it pans and zooms, and nothing on it is chosen or
    /// changed.
    pub read_only: bool,
    /// The nodes the output says something about, and what it says.
    pub flags: Vec<Flag<'a>>,
    /// The values of the frame the game is stopped in that belong to this graph.
    pub(crate) values: Vec<&'a Bubble>,
    /// Where the running game has been, and the document this graph is of.
    pub(crate) lit: Option<(&'a Lit, u128)>,
    /// When only what is related to the selection is shown in full: those
    /// nodes, in order.
    pub related: Option<Vec<NodeId>>,
    /// Whether a declaration is being dragged over the canvas.
    pub carried: bool,
}

#[derive(Default)]
struct State {
    gesture: RefCell<gesture::Interaction>,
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
        tree: &mut tree::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = layout::atomic(limits, Length::Fill, Length::Fill);
        let state = tree.state.downcast_mut::<State>();
        let gesture = state.gesture.get_mut();
        gesture.apply_request(self, node.bounds());
        self.zoom.set((gesture.zoom * 100.0).round() as u16);
        node
    }

    fn operate(
        &mut self,
        tree: &mut tree::Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.read_only {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(Some(&CANVAS_ID), layout.bounds(), state.gesture.get_mut());
        if crate::access::active() {
            let gesture = state.gesture.get_mut();
            gesture.apply_request(self, layout.bounds());
            let (offset, zoom) = (gesture.offset, gesture.zoom);
            semantics::describe(self, offset, zoom, layout.bounds(), operation);
        }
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
        let gesture = state.gesture.get_mut();
        gesture.apply_request(self, layout.bounds());
        gesture.update(self, event, layout.bounds(), cursor, shell);
        self.zoom.set((gesture.zoom * 100.0).round() as u16);
        // What execution lit keeps moving and fading on its own.
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event
            && self.lit.is_some_and(|(lit, _)| lit.animating(*now))
        {
            shell.request_redraw();
        }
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
            let mut gesture = state.gesture.borrow_mut();
            gesture.apply_request(self, layout.bounds());
            state
                .paint
                .borrow_mut()
                .draw(self, &gesture, renderer, layout.bounds(), clip, cursor);
        }
    }
}

impl<'a> From<GraphView<'a>> for Element<'a, Message> {
    fn from(view: GraphView<'a>) -> Self {
        Self::new(view)
    }
}

fn projection_failure(renderer: &mut Renderer, clip: Rectangle, error: visual::graph::GraphError) {
    use iced::advanced::text::{self, Renderer as _};
    renderer.fill_text(
        text::Text {
            content: ["Graph projection failed • ", error.message()].concat(),
            bounds: clip.size(),
            size: 14.0.into(),
            line_height: text::LineHeight::default(),
            font: renderer.default_font(),
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Basic,
            wrapping: text::Wrapping::Word,
        },
        clip.position(),
        crate::theme::colors().red,
        clip,
    );
}
