//! Where a node goes when nobody chose a place for it.

use super::{MAX_WIDTH, bounds, extent};
use iced::{Point, Rectangle, Size};
use visual::graph::{Contract, Graph, Kind, Position};

const GAP: f32 = 24.0;
/// Places tried below the preferred one before going past the whole graph.
const TRIES: usize = 64;

/// The largest box a node of `kind` presenting `contract` can take. It is
/// needed before the node exists, so the width is the widest its kind allows.
pub fn footprint(kind: Kind, contract: &Contract) -> Size {
    let width = if kind.symbol().is_some() || matches!(kind, Kind::Literal(_)) {
        MAX_WIDTH
    } else {
        228.0
    };
    let rows = contract.inputs().len().max(contract.outputs().len());
    Size::new(width, 48.0 + rows.max(1) as f32 * 25.0)
}

/// `preferred` if a box of `size` is clear of every node there, otherwise the
/// first clear place below it. The search is bounded; a graph that fills the
/// whole column gets the place to the right of all its nodes.
pub fn free_position(graph: &Graph, preferred: Position, size: Size) -> Position {
    let start = Point::new(preferred.x() as f32, preferred.y() as f32);
    let mut candidate = Rectangle::new(start, size);
    for _ in 0..TRIES {
        let blocking = graph.nodes().map(bounds);
        let below = blocking
            .filter(|other| candidate.intersects(other))
            .map(|other| other.y + other.height)
            .reduce(f32::max);
        match below {
            None => return Position::new(candidate.x as i32, candidate.y as i32),
            Some(bottom) => candidate.y = (bottom + GAP).ceil(),
        }
    }
    match extent(graph, &[]) {
        Some(all) => Position::new((all.x + all.width + GAP).ceil() as i32, preferred.y()),
        None => preferred,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Edit, GraphError, Session};

    fn with_nodes_at(positions: impl IntoIterator<Item = Position>) -> Result<Session, GraphError> {
        let mut session = Session::new(128, 256)?;
        for position in positions {
            session.apply(session.revision(), Edit::Add(Kind::Branch, position))?;
        }
        Ok(session)
    }

    #[test]
    fn a_clear_preferred_place_is_kept() -> Result<(), GraphError> {
        let session = with_nodes_at([Position::new(2_000, 2_000)])?;
        let size = footprint(Kind::Branch, Kind::Branch.contract());
        let found = free_position(session.graph(), Position::new(100, 50), size);
        assert_eq!(found, Position::new(100, 50));
        Ok(())
    }

    #[test]
    fn an_occupied_place_yields_the_same_clear_one_every_time() -> Result<(), GraphError> {
        let session = with_nodes_at([Position::new(100, 50), Position::new(120, 190)])?;
        let size = footprint(Kind::Branch, Kind::Branch.contract());
        let found = free_position(session.graph(), Position::new(100, 50), size);
        let taken = Rectangle::new(Point::new(found.x() as f32, found.y() as f32), size);
        assert!(
            session
                .graph()
                .nodes()
                .all(|node| !taken.intersects(&bounds(node)))
        );
        assert_eq!(
            free_position(session.graph(), Position::new(100, 50), size),
            found
        );
        Ok(())
    }

    #[test]
    fn a_full_column_is_left_after_a_bounded_search() -> Result<(), GraphError> {
        let column = (0..80).map(|row| Position::new(100, 50 + row * 130));
        let session = with_nodes_at(column)?;
        let size = footprint(Kind::Branch, Kind::Branch.contract());
        let found = free_position(session.graph(), Position::new(100, 50), size);
        let all = extent(session.graph(), &[]);
        assert!(all.is_some_and(|all| found.x() as f32 > all.x + all.width));
        assert_eq!(found.y(), 50);
        Ok(())
    }
}
