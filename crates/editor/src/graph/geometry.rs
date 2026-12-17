use iced::{Point, Rectangle, Size};
use visual::graph::{Endpoint, Graph, Kind, Node, NodeId};

pub fn origin(node: &Node) -> Point {
    Point::new(node.position().x() as f32, node.position().y() as f32)
}

pub fn size(node: &Node) -> Size {
    let width = (node.title().encode_utf16().count() as f32 * 7.0 + 42.0).clamp(158.0, 228.0);
    let rows = node
        .kind()
        .inputs()
        .len()
        .max(node.kind().outputs().len())
        .max(1);
    Size::new(
        if node.kind() == Kind::Reroute {
            100.0
        } else {
            width
        },
        48.0 + rows as f32 * 25.0,
    )
}

pub fn bounds(node: &Node) -> Rectangle {
    Rectangle::new(origin(node), size(node))
}

pub fn anchor(node: &Node, position: Point, output: bool, index: usize) -> Point {
    anchor_in(Rectangle::new(position, size(node)), output, index)
}

fn anchor_in(rect: Rectangle, output: bool, index: usize) -> Point {
    Point::new(
        rect.x + if output { rect.width } else { 0.0 },
        rect.y + 45.0 + index as f32 * 25.0,
    )
}

pub fn extent(graph: &Graph, selected: &[NodeId]) -> Option<Rectangle> {
    let mut nodes = graph
        .nodes()
        .filter(|node| selected.is_empty() || selected.binary_search(&node.id()).is_ok());
    let first = bounds(nodes.next()?);
    Some(nodes.fold(first, |total, node| {
        let next = bounds(node);
        let x = total.x.min(next.x);
        let y = total.y.min(next.y);
        Rectangle {
            x,
            y,
            width: (total.x + total.width).max(next.x + next.width) - x,
            height: (total.y + total.height).max(next.y + next.height) - y,
        }
    }))
}

pub struct Minimap {
    pub rect: Rectangle,
    pub world: Rectangle,
    pub scale: f32,
}

impl Minimap {
    pub fn new(graph: &Graph, viewport: Rectangle) -> Option<Self> {
        let mut world = extent(graph, &[])?;
        world.x -= 20.0;
        world.y -= 20.0;
        world.width += 40.0;
        world.height += 40.0;
        let rect = Rectangle {
            x: viewport.x + viewport.width - 162.0,
            y: viewport.y + viewport.height - 102.0,
            width: 150.0,
            height: 90.0,
        };
        let scale = (140.0 / world.width).min(80.0 / world.height);
        Some(Self { rect, world, scale })
    }

    pub fn project(&self, rect: Rectangle) -> Rectangle {
        Rectangle {
            x: self.rect.x + 5.0 + (rect.x - self.world.x) * self.scale,
            y: self.rect.y + 5.0 + (rect.y - self.world.y) * self.scale,
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        }
    }

    pub fn point(&self, point: Point) -> Point {
        Point::new(
            (point.x - self.rect.x - 5.0) / self.scale + self.world.x,
            (point.y - self.rect.y - 5.0) / self.scale + self.world.y,
        )
    }
}

pub(super) enum NodeHit<'a> {
    Body(&'a Node),
    Pin(Endpoint, bool),
}

/// Reverse painter order is authoritative for both body and pin hot zones.
/// A covered pin must never intercept a visible node's gesture.
pub(super) fn hit_node(graph: &Graph, point: Point, radius: f32) -> Option<NodeHit<'_>> {
    let radius_squared = radius * radius;
    for node in graph.nodes().rev() {
        let rect = bounds(node);
        if point.x < rect.x - radius
            || point.x > rect.x + rect.width + radius
            || point.y < rect.y - radius
            || point.y > rect.y + rect.height + radius
        {
            continue;
        }
        let mut nearest = None;
        for (output, pins) in [(true, node.kind().outputs()), (false, node.kind().inputs())] {
            for (index, (pin, _)) in pins.iter().enumerate() {
                let delta = anchor_in(rect, output, index) - point;
                let distance = delta.x * delta.x + delta.y * delta.y;
                if distance <= radius_squared && nearest.is_none_or(|(best, _, _)| distance < best)
                {
                    nearest = Some((
                        distance,
                        Endpoint {
                            node: node.id(),
                            pin: *pin,
                        },
                        output,
                    ));
                }
            }
        }
        if let Some((_, endpoint, output)) = nearest {
            return Some(NodeHit::Pin(endpoint, output));
        }
        if rect.contains(point) {
            return Some(NodeHit::Body(node));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Edit, GraphError, Pin, Position, Session};

    #[test]
    fn covered_pin_cannot_intercept_top_node() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let lower = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Health, Position::new(0, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        let upper = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Boolean, Position::new(100, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        let node = session.graph().node(lower).ok_or(GraphError::MissingNode)?;
        let point = anchor(node, origin(node), true, 0);
        assert!(matches!(
            hit_node(session.graph(), point, 10.0),
            Some(NodeHit::Body(node)) if node.id() == upper
        ));
        session.apply(session.revision(), Edit::Delete(upper))?;
        assert!(matches!(
            hit_node(session.graph(), point, 10.0),
            Some(NodeHit::Pin(endpoint, true)) if endpoint.node == lower
        ));
        Ok(())
    }

    #[test]
    fn nearest_pin_wins_when_hot_zones_overlap() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let id = session
            .apply(
                session.revision(),
                Edit::Add(Kind::Branch, Position::new(0, 0)),
            )?
            .ok_or(GraphError::MissingNode)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        let point = anchor(node, origin(node), true, 1);
        assert!(matches!(
            hit_node(session.graph(), point, 50.0),
            Some(NodeHit::Pin(endpoint, true)) if endpoint.node == id && endpoint.pin == Pin::False
        ));
        Ok(())
    }
}
