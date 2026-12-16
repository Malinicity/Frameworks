use super::geometry::bounds;
use iced::Rectangle;
use visual::graph::{Graph, GraphError, NodeId, Position};

#[derive(Clone, Copy, Debug)]
pub enum Arrangement {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    Horizontal,
    Vertical,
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

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Edit, Kind, Session};

    #[test]
    fn align_and_distribute_share_rendered_bounds() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let mut ids = Vec::new();
        for (x, y) in [(0, 20), (250, 80), (700, 150)] {
            ids.push(
                session
                    .apply(
                        session.revision(),
                        Edit::Add(Kind::Health, Position::new(x, y)),
                    )?
                    .ok_or(GraphError::MissingNode)?,
            );
        }
        let moves = arrange(session.graph(), &ids, Arrangement::Top)?;
        session.move_nodes(session.revision(), moves)?;
        assert!(
            session
                .graph()
                .nodes()
                .all(|node| node.position().y() == 20)
        );
        let moves = arrange(session.graph(), &ids, Arrangement::Horizontal)?;
        session.move_nodes(session.revision(), moves)?;
        let mut nodes = session.graph().nodes();
        let first = nodes.next().ok_or(GraphError::MissingNode)?;
        let middle = nodes.next().ok_or(GraphError::MissingNode)?;
        let last = nodes.next().ok_or(GraphError::MissingNode)?;
        assert_eq!(first.position().x(), 0);
        assert_eq!(middle.position().x(), 350);
        assert_eq!(last.position().x(), 700);
        Ok(())
    }
}
