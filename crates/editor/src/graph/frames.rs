use super::{coordinates::drag_position, geometry::extent};
use iced::{Point, Rectangle, Size};
use visual::graph::{FrameId, FrameRect, Graph, GraphError, NodeId, Position};

#[derive(Clone, Copy, Debug)]
pub enum FrameDrag {
    Move,
    Resize,
}

pub fn frame_bounds(rect: FrameRect) -> Rectangle {
    Rectangle::new(
        Point::new(rect.position().x() as f32, rect.position().y() as f32),
        Size::new(rect.width() as f32, rect.height() as f32),
    )
}

pub fn handle(rect: Rectangle) -> Rectangle {
    Rectangle::new(
        Point::new(rect.x + rect.width - 14.0, rect.y + rect.height - 14.0),
        Size::new(14.0, 14.0),
    )
}

pub fn hit_frame(graph: &Graph, point: Point) -> Option<(FrameId, FrameRect, FrameDrag)> {
    graph.frames().rev().find_map(|frame| {
        let rect = frame.rect();
        let bounds = frame_bounds(rect);
        if handle(bounds).contains(point) {
            Some((frame.id(), rect, FrameDrag::Resize))
        } else if (Rectangle {
            height: 30.0,
            ..bounds
        })
        .contains(point)
        {
            Some((frame.id(), rect, FrameDrag::Move))
        } else {
            None
        }
    })
}

fn integer(value: f64) -> Result<i32, GraphError> {
    if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
        Ok(value as i32)
    } else {
        Err(GraphError::Exhausted)
    }
}

pub fn new_frame_rect(
    graph: &Graph,
    ids: &[NodeId],
    position: Option<Position>,
) -> Result<FrameRect, GraphError> {
    if !ids.is_empty() {
        let bounds = extent(graph, ids).ok_or(GraphError::MissingNode)?;
        let x = integer(f64::from(bounds.x).floor() - 24.0)?;
        let y = integer(f64::from(bounds.y).floor() - 52.0)?;
        return FrameRect::new(
            Position::new(x, y),
            ((bounds.width.ceil() + 48.0) as u32).max(FrameRect::MIN_WIDTH),
            ((bounds.height.ceil() + 76.0) as u32).max(FrameRect::MIN_HEIGHT),
        );
    }
    let position = match position {
        Some(position) => position,
        None => Position::new(100, 80),
    };
    FrameRect::new(position, 340, 200)
}

pub fn drag_frame(
    rect: FrameRect,
    start: Point,
    end: Point,
    mode: FrameDrag,
    snap: bool,
) -> Result<FrameRect, GraphError> {
    match mode {
        FrameDrag::Move => rect.at(drag_position(rect.position(), start, end, snap)?),
        FrameDrag::Resize => {
            if (end.x - start.x).abs() + (end.y - start.y).abs() <= 2.0 {
                return Ok(rect);
            }
            let quantize = |value: f32, min: u32| {
                let value = if snap {
                    (value / 20.0).round() * 20.0
                } else {
                    value.round()
                };
                value.clamp(min as f32, FrameRect::MAX_SIZE as f32) as u32
            };
            if !end.x.is_finite() || !end.y.is_finite() {
                return Err(GraphError::InvalidFrameSize);
            }
            FrameRect::new(
                rect.position(),
                quantize(rect.width() as f32 + end.x - start.x, FrameRect::MIN_WIDTH),
                quantize(
                    rect.height() as f32 + end.y - start.y,
                    FrameRect::MIN_HEIGHT,
                ),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Edit, Kind, Session};

    #[test]
    fn every_kind_fits_a_valid_comment_frame() -> Result<(), GraphError> {
        let mut session = Session::new(32, 64)?;
        for kind in Kind::ALL {
            let id = session
                .apply(session.revision(), Edit::Add(kind, Position::new(0, 0)))?
                .ok_or(GraphError::MissingNode)?;
            let rect = new_frame_rect(session.graph(), &[id], None)?;
            let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
            let bounds = super::super::geometry::bounds(node);
            let frame = frame_bounds(rect);
            assert!(frame.x <= bounds.x && frame.y <= bounds.y);
            assert!(frame.x + frame.width >= bounds.x + bounds.width);
            assert!(frame.y + frame.height >= bounds.y + bounds.height);
            let frame_id = session.add_frame(session.revision(), "Comment", rect, &[id])?;
            session.undo(session.revision())?;
            assert!(session.graph().frame(frame_id).is_none());
            assert!(session.graph().node(id).is_some());
        }
        Ok(())
    }

    #[test]
    fn each_catalog_member_moves_once_and_survives_resize_and_deletion() -> Result<(), GraphError> {
        for kind in Kind::ALL {
            let mut session = Session::new(2, 12)?;
            let id = session
                .apply(session.revision(), Edit::Add(kind, Position::new(24, 52)))?
                .ok_or(GraphError::MissingNode)?;
            let rect = new_frame_rect(session.graph(), &[id], None)?;
            assert_eq!(rect.position(), Position::new(0, 0));
            let size = super::super::geometry::size(
                session.graph().node(id).ok_or(GraphError::MissingNode)?,
            );
            assert!(rect.width() >= FrameRect::MIN_WIDTH.max(size.width as u32 + 48));
            assert!(rect.height() >= FrameRect::MIN_HEIGHT.max(size.height as u32 + 76));
            let frame = session.add_frame(session.revision(), "Layout", rect, &[id])?;
            let moved = FrameRect::new(Position::new(-32, 45), rect.width(), rect.height())?;
            let resized = FrameRect::new(moved.position(), rect.width() + 20, rect.height() + 60)?;
            let position = |s: &Session| s.graph().node(id).map(|n| n.position());
            session.layout_frame(session.revision(), frame, moved)?;
            assert_eq!(position(&session), Some(Position::new(-8, 97)));
            session.layout_frame(session.revision(), frame, resized)?;
            assert_eq!(position(&session), Some(Position::new(-8, 97)));
            session.undo(session.revision())?;
            assert_eq!(session.graph().frame(frame).map(|f| f.rect()), Some(moved));
            session.undo(session.revision())?;
            assert_eq!(position(&session), Some(Position::new(24, 52)));
            session.redo(session.revision())?;
            session.redo(session.revision())?;
            assert_eq!(
                session.graph().frame(frame).map(|f| f.rect()),
                Some(resized)
            );
            session.delete_frame(session.revision(), frame)?;
            assert!(session.graph().frame(frame).is_none());
            assert_eq!(position(&session), Some(Position::new(-8, 97)));
        }
        Ok(())
    }
}
