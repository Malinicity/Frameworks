use super::geometry::bounds;
use super::shapes::WireShape;
use iced::Rectangle;
use std::collections::BTreeMap;
use visual::graph::{Graph, GraphError, NodeId, Position};

mod flow;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arrangement {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    Horizontal,
    Vertical,
    /// Each node moved up or down until the wire that reaches it is level.
    Straighten,
    /// Columns that follow the wires, from left to right, without overlaps.
    Auto,
}

impl Arrangement {
    pub const fn minimum(self) -> usize {
        match self {
            Self::Horizontal | Self::Vertical => 3,
            _ => 2,
        }
    }
}

pub fn arrange(
    graph: &Graph,
    ids: &[NodeId],
    mode: Arrangement,
) -> Result<Vec<(NodeId, Position)>, GraphError> {
    if ids.len() < mode.minimum() {
        return Err(GraphError::NoChange);
    }
    if matches!(mode, Arrangement::Straighten) {
        return straighten(graph, ids);
    }
    if matches!(mode, Arrangement::Auto) {
        return flow::arrange(graph, ids);
    }
    let mut items = Vec::new();
    items
        .try_reserve_exact(ids.len())
        .map_err(|_| GraphError::Capacity)?;
    for id in ids {
        let node = graph.node(*id).ok_or(GraphError::MissingNode)?;
        items.push((*id, bounds(node)));
    }
    let horizontal = matches!(
        mode,
        Arrangement::Left | Arrangement::Center | Arrangement::Right | Arrangement::Horizontal
    );
    let begin = |rect: Rectangle| if horizontal { rect.x } else { rect.y };
    let size = |rect: Rectangle| if horizontal { rect.width } else { rect.height };
    let start = items
        .iter()
        .map(|(_, rect)| begin(*rect))
        .fold(f32::INFINITY, f32::min);
    let end = items
        .iter()
        .map(|(_, rect)| begin(*rect) + size(*rect))
        .fold(f32::NEG_INFINITY, f32::max);
    items.sort_unstable_by(|(a, ar), (b, br)| {
        begin(*ar).total_cmp(&begin(*br)).then_with(|| a.cmp(b))
    });
    let total: f32 = items.iter().map(|(_, rect)| size(*rect)).sum();
    let gap = (end - start - total) / (items.len() - 1) as f32;
    let mut cursor = start;
    let mut moves = Vec::new();
    moves
        .try_reserve_exact(ids.len())
        .map_err(|_| GraphError::Capacity)?;
    for (id, rect) in items {
        let at = match mode {
            Arrangement::Left | Arrangement::Top => start,
            Arrangement::Center | Arrangement::Middle => (start + end - size(rect)) * 0.5,
            Arrangement::Right | Arrangement::Bottom => end - size(rect),
            Arrangement::Horizontal | Arrangement::Vertical => {
                let at = cursor;
                cursor += size(rect) + gap;
                at
            }
            Arrangement::Straighten | Arrangement::Auto => return Err(GraphError::NoChange),
        };
        if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&f64::from(at)) {
            return Err(GraphError::Exhausted);
        }
        let original = graph.node(id).ok_or(GraphError::MissingNode)?.position();
        let position = if horizontal {
            Position::new(at.round() as i32, original.y())
        } else {
            Position::new(original.x(), at.round() as i32)
        };
        moves.push((id, position));
    }
    Ok(moves)
}

/// Level, from left to right, the wire into the first connected input of each
/// node: execution comes first, so it is the one a chain is read by.
fn straighten(graph: &Graph, ids: &[NodeId]) -> Result<Vec<(NodeId, Position)>, GraphError> {
    let mut order = Vec::new();
    order
        .try_reserve_exact(ids.len())
        .map_err(|_| GraphError::Capacity)?;
    for id in ids {
        let node = graph.node(*id).ok_or(GraphError::MissingNode)?;
        order.push((node.position().x(), node.position().y(), *id));
    }
    order.sort_unstable();
    let mut shifts: BTreeMap<NodeId, f32> = BTreeMap::new();
    let mut moves = Vec::new();
    moves
        .try_reserve_exact(ids.len())
        .map_err(|_| GraphError::Capacity)?;
    for (x, y, id) in order {
        let mut level: Option<(usize, f32)> = None;
        for link in graph.edges().filter(|link| link.to.node == id) {
            // Only nodes already levelled, so a loop of wires cannot chase itself.
            let Some(shift) = shifts.get(&link.from.node) else {
                continue;
            };
            let (shape, _, input) = WireShape::resolve(graph, link)?;
            if level.is_none_or(|(held, _)| input < held) {
                level = Some((input, shape.from.y + shift - shape.to.y));
            }
        }
        let shift = level.map_or(0.0, |(_, shift)| shift);
        let at = f64::from(y) + f64::from(shift.round());
        if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&at) {
            return Err(GraphError::Exhausted);
        }
        shifts.insert(id, shift.round());
        moves.push((id, Position::new(x, at as i32)));
    }
    Ok(moves)
}
