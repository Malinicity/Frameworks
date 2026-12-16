use iced::{Point, Rectangle};
use visual::graph::{GraphError, Position};

pub(super) fn marquee(start: Point, end: Point) -> Rectangle {
    Rectangle {
        x: start.x.min(end.x),
        y: start.y.min(end.y),
        width: (start.x - end.x).abs(),
        height: (start.y - end.y).abs(),
    }
}

pub(super) fn drag_position(
    origin: Position,
    start: Point,
    end: Point,
    snap: bool,
) -> Result<Position, GraphError> {
    if (end.x - start.x).abs() + (end.y - start.y).abs() <= 2.0 {
        return Ok(origin);
    }
    let quantize = |value: f64| {
        let value = if snap {
            (value / 20.0).round() * 20.0
        } else {
            value.round()
        };
        if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
            Ok(value as i32)
        } else {
            Err(GraphError::Exhausted)
        }
    };
    Ok(Position::new(
        quantize(f64::from(origin.x()) + f64::from(end.x) - f64::from(start.x))?,
        quantize(f64::from(origin.y()) + f64::from(end.y) - f64::from(start.y))?,
    ))
}
