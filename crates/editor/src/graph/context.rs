use super::GraphView;
use super::geometry::bounds as node_bounds;
use super::gesture::hit_pin;
use super::shapes::WireShape;
use crate::studio::GraphTab;
use iced::{Point, Rectangle};
use visual::graph::{Endpoint, FrameId, Link, NodeId, Position, Revision};

#[derive(Clone, Copy, Debug)]
pub enum ContextTarget {
    Canvas,
    Frame(FrameId),
    Node(NodeId),
    Input(Endpoint),
    Output(Endpoint),
    Wire(Link),
}

impl ContextTarget {
    pub const fn node(self) -> Option<NodeId> {
        match self {
            Self::Canvas | Self::Frame(_) => None,
            Self::Node(id) => Some(id),
            Self::Input(pin) | Self::Output(pin) => Some(pin.node),
            Self::Wire(link) => Some(link.to.node),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ContextRequest {
    pub tab: GraphTab,
    pub revision: Revision,
    pub target: ContextTarget,
    pub position: Position,
    pub screen: Point,
}

pub(super) fn request(
    view: &GraphView<'_>,
    world: Point,
    screen: Point,
    bounds: Rectangle,
    radius: f32,
) -> ContextRequest {
    let target = if let Some(endpoint) = hit_pin(view, world, true, radius) {
        ContextTarget::Output(endpoint)
    } else if let Some(endpoint) = hit_pin(view, world, false, radius) {
        ContextTarget::Input(endpoint)
    } else if let Some(node) = view
        .graph
        .nodes()
        .rev()
        .find(|node| node_bounds(node).contains(world))
    {
        ContextTarget::Node(node.id())
    } else if let Some((id, _, _)) = super::frames::hit_frame(view.graph, world) {
        ContextTarget::Frame(id)
    } else {
        let wire = view.graph.edges().find(|link| {
            WireShape::resolve(view.graph, *link)
                .is_ok_and(|(shape, _, _)| shape.hit(world, radius))
        });
        wire.map_or(ContextTarget::Canvas, ContextTarget::Wire)
    };
    ContextRequest {
        tab: view.tab,
        revision: view.revision,
        target,
        position: Position::new(world.x.round() as i32, world.y.round() as i32),
        screen: Point::new(
            screen.x.min(bounds.x + (bounds.width - 264.0).max(0.0)),
            screen.y.min(bounds.y + (bounds.height - 292.0).max(0.0)),
        ),
    }
}
