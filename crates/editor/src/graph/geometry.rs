use iced::{Point, Rectangle, Size, Vector};
use visual::graph::{Endpoint, Given, Graph, Kind, Node, NodeId, PinSpec, ValueType};

mod placement;

pub use placement::{footprint, free_position};

pub fn origin(node: &Node) -> Point {
    Point::new(node.position().x() as f32, node.position().y() as f32)
}

pub fn size(node: &Node) -> Size {
    let title = (node.title().encode_utf16().count() as f32 * 7.0 + 42.0).clamp(158.0, 228.0);
    let rows = node.inputs().len().max(node.outputs().len()).max(1);
    let kind = node.kind();
    let width = if matches!(kind, Kind::Reroute | Kind::Relay(_)) {
        100.0
    } else if kind.symbol().is_some() || matches!(kind, Kind::Literal(_)) {
        title.max(rows_width(node)).min(MAX_WIDTH)
    } else {
        // Wide enough too for the value each unconnected input shows.
        let values = rows_width(node).min(MAX_WIDTH);
        title.max(facing_width(node)).max(values)
    };
    Size::new(width, 48.0 + rows as f32 * 25.0)
}

const MAX_WIDTH: f32 = 360.0;
/// What a row keeps for the value of its input.
const VALUE_ROOM: f32 = 52.0;

/// Room for the name of a pin and the badge of its type.
fn side_width(spec: Option<&PinSpec>) -> f32 {
    spec.map_or(0.0, |spec| {
        let badge = if spec.ty == ValueType::Execution {
            0.0
        } else {
            spec.ty.label().len() as f32 * 5.4 + 8.0
        };
        spec.label().chars().count() as f32 * 6.2 + badge
    })
}

/// Room for the rows whose two ends both show a type, so they do not cross.
fn facing_width(node: &Node) -> f32 {
    let typed = |spec: &&PinSpec| spec.ty != ValueType::Execution;
    let rows = node.inputs().iter().zip(node.outputs());
    rows.filter(|(input, output)| typed(input) && typed(output))
        .map(|(input, output)| 34.0 + side_width(Some(input)) + side_width(Some(output)))
        .fold(0.0, f32::max)
}

/// Room for the widest row of a node whose pin names are authored.
fn rows_width(node: &Node) -> f32 {
    let value = node.literal().map_or(0.0, |_| 64.0);
    let (inputs, outputs) = (node.inputs(), node.outputs());
    let given = |spec: Option<&PinSpec>| {
        if spec.is_some_and(Given::takes) {
            VALUE_ROOM
        } else {
            0.0
        }
    };
    (0..inputs.len().max(outputs.len()))
        .map(|row| {
            40.0 + value
                + given(inputs.get(row))
                + side_width(inputs.get(row))
                + side_width(outputs.get(row))
        })
        .fold(0.0, f32::max)
}

pub fn bounds(node: &Node) -> Rectangle {
    Rectangle::new(origin(node), size(node))
}

pub const CORNER_RADIUS: f32 = 7.0;
pub const SHADOW_OFFSET: Vector = Vector::new(0.0, 5.0);
/// How far the soft edge of a shadow or of a glow reaches.
pub const SHADOW_BLUR: f32 = 12.0;
pub const PIN_RADIUS: f32 = 4.5;
/// Half extent of the execution pin triangle.
pub const EXEC_PIN_HALF: f32 = 5.0;
// Miter of the sharpest stroked pin vertex, beyond the pin's own extent.
const PIN_STROKE: f32 = 2.0;
const BORDER_STROKE: f32 = 1.0;
const TEXT_INSET: f32 = 10.0;
const TEXT_MARGIN: f32 = 4.0;

/// Everything a node projection may paint: body and border, pins that stick
/// out of both sides, the soft shadow under it and the glow around it. Layout
/// bounds stay [`bounds`]; interaction zones are defined by [`hit_node`] and
/// ignore both.
pub fn paint_bounds(node: &Node) -> Rectangle {
    let body = bounds(node);
    let side = SHADOW_BLUR.max(EXEC_PIN_HALF + PIN_STROKE);
    let top = (SHADOW_BLUR - SHADOW_OFFSET.y).max(BORDER_STROKE);
    let bottom = (SHADOW_BLUR + SHADOW_OFFSET.y).max(BORDER_STROKE);
    Rectangle {
        x: body.x - side,
        y: body.y - top,
        width: body.width + 2.0 * side,
        height: body.height + top + bottom,
    }
}

/// Conservative region containing every glyph of a node projection.
pub fn text_bounds(node: &Node) -> Rectangle {
    let body = bounds(node);
    Rectangle {
        x: body.x + TEXT_INSET,
        y: body.y + TEXT_MARGIN,
        width: body.width - 2.0 * TEXT_INSET,
        height: body.height - 2.0 * TEXT_MARGIN,
    }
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
        for (output, pins) in [(true, node.outputs()), (false, node.inputs())] {
            for (index, spec) in pins.iter().enumerate() {
                let delta = anchor_in(rect, output, index) - point;
                let distance = delta.x * delta.x + delta.y * delta.y;
                if distance <= radius_squared && nearest.is_none_or(|(best, _, _)| distance < best)
                {
                    nearest = Some((
                        distance,
                        Endpoint {
                            node: node.id(),
                            pin: spec.pin,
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

/// The node under `point` that follows the selected one in reverse painter
/// order, wrapping to the top. Without a single selected candidate it is the top.
pub(super) fn body_below(graph: &Graph, point: Point, selected: &[NodeId]) -> Option<NodeId> {
    let under = || {
        graph
            .nodes()
            .rev()
            .filter(move |node| bounds(node).contains(point))
            .map(Node::id)
    };
    let next = match selected {
        [current] => under().skip_while(|id| id != current).nth(1),
        _ => None,
    };
    next.or_else(|| under().next())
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
    fn paint_bounds_contain_pins_and_shadow_without_widening_hits() -> Result<(), GraphError> {
        for kind in Kind::ALL {
            let mut session = Session::new(2, 4)?;
            let id = session
                .apply(session.revision(), Edit::Add(kind, Position::new(40, 60)))?
                .ok_or(GraphError::MissingNode)?;
            let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
            let (body, paint) = (bounds(node), paint_bounds(node));
            for (output, pins) in [(false, kind.inputs()), (true, kind.outputs())] {
                for index in 0..pins.len() {
                    let pin = anchor(node, origin(node), output, index);
                    assert!(paint.contains(pin - Vector::new(EXEC_PIN_HALF, EXEC_PIN_HALF)));
                    assert!(paint.contains(pin + Vector::new(EXEC_PIN_HALF, EXEC_PIN_HALF)));
                }
            }
            let below = body.y + body.height + SHADOW_OFFSET.y + SHADOW_BLUR - 0.5;
            let above = body.y - (SHADOW_BLUR - SHADOW_OFFSET.y) + 0.5;
            for reach in [
                Point::new(body.x - SHADOW_BLUR + 0.5, below),
                Point::new(body.x + body.width + SHADOW_BLUR - 0.5, above),
            ] {
                assert!(paint.contains(reach), "{kind:?}: {reach:?}");
                assert!(hit_node(session.graph(), reach, 0.0).is_none());
            }
            let text = text_bounds(node);
            assert!(text.x > body.x && text.x + text.width < body.x + body.width);
            assert!(text.y > body.y && text.y + text.height < body.y + body.height);
        }
        Ok(())
    }

    #[test]
    fn repeated_selection_below_reaches_every_stacked_node() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let mut ids = Vec::new();
        for _ in 0..3 {
            let edit = Edit::Add(Kind::Health, Position::new(0, 0));
            ids.extend(session.apply(session.revision(), edit)?);
        }
        let point = Point::new(60.0, 40.0);
        let mut selected = Vec::new();
        let mut visited = Vec::new();
        for _ in 0..4 {
            let next = body_below(session.graph(), point, &selected);
            selected.clear();
            selected.extend(next);
            visited.extend(next);
        }
        ids.reverse();
        assert_eq!(visited.get(..3), Some(ids.as_slice()));
        assert_eq!(visited.get(3), ids.first());
        assert_eq!(
            body_below(session.graph(), Point::new(-900.0, 0.0), &[]),
            None
        );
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

#[cfg(test)]
mod declared;

/// The band under a node the output says something about.
pub fn flag_band(node: &Node) -> Rectangle {
    let body = bounds(node);
    Rectangle {
        x: body.x,
        y: body.y + body.height + 2.0,
        width: body.width,
        height: 16.0,
    }
}

/// The mark on the header of that node.
pub fn flag_mark(node: &Node) -> Rectangle {
    let body = bounds(node);
    Rectangle {
        x: body.x + body.width - 11.0,
        y: body.y - 7.0,
        width: 18.0,
        height: 18.0,
    }
}
