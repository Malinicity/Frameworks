use super::GraphView;
use super::geometry::{NodeHit, hit_node};
use super::shapes::WireShape;
use crate::studio::GraphTab;
use iced::{Point, Rectangle, Size};
use visual::graph::{Endpoint, FrameId, Graph, Link, NodeId, Position, Revision};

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
    let target = match hit_node(view.graph, world, radius) {
        Some(NodeHit::Pin(endpoint, true)) => ContextTarget::Output(endpoint),
        Some(NodeHit::Pin(endpoint, false)) => ContextTarget::Input(endpoint),
        Some(NodeHit::Body(node)) => ContextTarget::Node(node.id()),
        // Wires are painted above comment frames, so they are resolved first.
        None => match hit_wire(view.graph, world, radius) {
            Some(link) => ContextTarget::Wire(link),
            None => super::frames::hit_frame(view.graph, world)
                .map_or(ContextTarget::Canvas, |(id, _, _)| ContextTarget::Frame(id)),
        },
    };
    ContextRequest {
        tab: view.tab,
        revision: view.revision,
        target,
        position: Position::new(world.x.round() as i32, world.y.round() as i32),
        screen: kept_over(screen, bounds, Size::new(264.0, 292.0)),
    }
}

/// Where a popup of this size opens for a pointer at `screen`: there, or as
/// near as keeps it over the canvas.
pub(super) fn kept_over(screen: Point, bounds: Rectangle, size: Size) -> Point {
    Point::new(
        screen
            .x
            .min(bounds.x + (bounds.width - size.width).max(0.0)),
        screen
            .y
            .min(bounds.y + (bounds.height - size.height).max(0.0)),
    )
}

pub(super) fn hit_wire(graph: &Graph, point: Point, radius: f32) -> Option<Link> {
    // Closest curve wins; equal distances use reverse painter order.
    graph
        .edges()
        .filter_map(|link| {
            let (shape, _, _) = WireShape::resolve(graph, link).ok()?;
            shape
                .hit_distance(point, radius)
                .map(|distance| (distance, link))
        })
        .min_by(|(a, first), (b, second)| a.total_cmp(b).then_with(|| second.id.cmp(&first.id)))
        .map(|(_, link)| link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Edit, GraphError, Kind, Pin, Session};

    #[test]
    fn coincident_wire_context_targets_topmost_identity() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let source = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Health, Position::new(0, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        let from = Endpoint {
            node: source,
            pin: Pin::Value,
        };
        for _ in 0..2 {
            let target = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Subtract, Position::new(250, 0)),
                )?
                .ok_or(GraphError::MissingNode)?;
            session.apply(
                session.revision(),
                Edit::Connect(
                    from,
                    Endpoint {
                        node: target,
                        pin: Pin::Left,
                    },
                ),
            )?;
        }
        let top = session
            .graph()
            .edges()
            .max_by_key(|link| link.id)
            .ok_or(GraphError::InvalidPin)?;
        let (shape, _, _) = WireShape::resolve(session.graph(), top)?;
        let point = Point::new((shape.from.x + shape.to.x) * 0.5, shape.from.y);
        assert_eq!(
            hit_wire(session.graph(), point, 4.0).map(|link| link.id),
            Some(top.id)
        );
        session.apply(session.revision(), Edit::Unlink(top.from, top.to))?;
        assert_eq!(session.graph().edges().count(), 1);
        assert_ne!(
            hit_wire(session.graph(), point, 4.0).map(|link| link.id),
            Some(top.id)
        );
        assert!(hit_wire(session.graph(), point, 4.0).is_some());
        Ok(())
    }
}

#[cfg(test)]
mod distance_tests {
    use super::*;
    use visual::graph::{Edit, GraphError, Kind, Pin, Session};

    #[test]
    fn closer_wire_wins_over_newer_nearby_wire() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        for y in [0, 8] {
            let source = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Health, Position::new(0, y)),
                )?
                .ok_or(GraphError::MissingNode)?;
            let target = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Subtract, Position::new(250, y)),
                )?
                .ok_or(GraphError::MissingNode)?;
            session.apply(
                session.revision(),
                Edit::Connect(
                    Endpoint {
                        node: source,
                        pin: Pin::Value,
                    },
                    Endpoint {
                        node: target,
                        pin: Pin::Left,
                    },
                ),
            )?;
        }
        let first = session
            .graph()
            .edges()
            .min_by_key(|link| link.id)
            .ok_or(GraphError::InvalidPin)?;
        let (shape, _, _) = WireShape::resolve(session.graph(), first)?;
        let point = Point::new((shape.from.x + shape.to.x) * 0.5, shape.from.y);
        assert_eq!(
            hit_wire(session.graph(), point, 10.0).map(|link| link.id),
            Some(first.id)
        );
        Ok(())
    }
}

#[cfg(test)]
mod layering_tests {
    use super::*;
    use crate::studio::GraphTab;
    use iced::Size;
    use std::cell::Cell;
    use visual::graph::{Edit, FrameRect, GraphError, Kind, Pin, Session};

    #[test]
    fn wire_painted_over_a_frame_header_owns_the_context() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let source = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Health, Position::new(0, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        let target = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Subtract, Position::new(500, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        session.apply(
            session.revision(),
            Edit::Connect(
                Endpoint {
                    node: source,
                    pin: Pin::Value,
                },
                Endpoint {
                    node: target,
                    pin: Pin::Left,
                },
            ),
        )?;
        let frame = session.add_frame(
            session.revision(),
            "Header",
            FrameRect::new(Position::new(190, 30), 260, 200)?,
            &[],
        )?;
        let zoom = Cell::new(100);
        let view = GraphView {
            graph: session.graph(),
            tab: GraphTab::default(),
            zoom: &zoom,
            snap: false,
            revision: session.revision(),
            selected: &[],
            selected_frame: None,
            camera: Default::default(),
            minimap: false,
            popup_open: false,
            pointed: None,
            read_only: false,
            flags: Vec::new(),
            related: None,
            carried: false,
            values: Vec::new(),
            lit: None,
            symbols: None,
            declared: 0,
        };
        let bounds = Rectangle::with_size(Size::new(1000.0, 800.0));
        let link = session
            .graph()
            .edges()
            .next()
            .ok_or(GraphError::InvalidPin)?;
        let (shape, _, _) = WireShape::resolve(session.graph(), link)?;
        let on_wire = Point::new((shape.from.x + shape.to.x) * 0.5, shape.from.y);
        let target_at = |point| request(&view, point, point, bounds, 6.0).target;
        assert!(matches!(target_at(on_wire), ContextTarget::Wire(hit) if hit.id == link.id));
        assert!(matches!(
            target_at(Point::new(440.0, 34.0)),
            ContextTarget::Frame(id) if id == frame
        ));
        Ok(())
    }
}
