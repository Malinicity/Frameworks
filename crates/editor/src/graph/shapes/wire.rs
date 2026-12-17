//! Cubic connection projection shared by painting and hit testing.

use super::tint;
use crate::graph::geometry::{anchor, origin};
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Vector};
use visual::graph::{Graph, GraphError, Link};

const WIRE_PADDING: f32 = 4.0;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::graph) struct WireShape {
    pub(in crate::graph) from: Point,
    pub(in crate::graph) to: Point,
    pub(in crate::graph) color: Color,
}

impl WireShape {
    pub(in crate::graph) fn resolve(
        graph: &Graph,
        link: Link,
    ) -> Result<(Self, usize, usize), GraphError> {
        let source = graph.node(link.from.node).ok_or(GraphError::MissingNode)?;
        let target = graph.node(link.to.node).ok_or(GraphError::MissingNode)?;
        let output = source
            .outputs()
            .iter()
            .position(|spec| spec.pin == link.from.pin)
            .ok_or(GraphError::InvalidPin)?;
        let input = target
            .inputs()
            .iter()
            .position(|spec| spec.pin == link.to.pin)
            .ok_or(GraphError::InvalidPin)?;
        let ty = graph.stored_type(link.from, link.to)?;
        Ok((
            Self {
                from: anchor(source, origin(source), true, output),
                to: anchor(target, origin(target), false, input),
                color: tint(ty),
            },
            output,
            input,
        ))
    }

    fn controls(self) -> (Point, Point) {
        let reach = self.reach();
        (
            Point::new(self.from.x + reach, self.from.y),
            Point::new(self.to.x - reach, self.to.y),
        )
    }

    /// The point of the curve at `t`, which runs from 0 at the output to 1 at
    /// the input.
    pub(in crate::graph) fn at(self, t: f32) -> Point {
        let (a, b) = self.controls();
        let u = 1.0 - t;
        let cubic = |start: f32, control_a: f32, control_b: f32, end: f32| {
            u * u * u * start
                + 3.0 * u * u * t * control_a
                + 3.0 * u * t * t * control_b
                + t * t * t * end
        };
        Point::new(
            cubic(self.from.x, a.x, b.x, self.to.x),
            cubic(self.from.y, a.y, b.y, self.to.y),
        )
    }

    pub(in crate::graph) fn hit_distance(self, point: Point, radius: f32) -> Option<f32> {
        let bounds = self.bounds();
        if point.x < bounds.x - radius
            || point.x > bounds.x + bounds.width + radius
            || point.y < bounds.y - radius
            || point.y > bounds.y + bounds.height + radius
        {
            return None;
        }
        let mut previous = self.from;
        let mut closest = f32::INFINITY;
        for step in 1..=24 {
            let t = step as f32 / 24.0;
            let next = self.at(t);
            let line = next - previous;
            let delta = point - previous;
            let length = line.x * line.x + line.y * line.y;
            let projection = if length > 0.0 {
                ((delta.x * line.x + delta.y * line.y) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let x = delta.x - line.x * projection;
            let y = delta.y - line.y * projection;
            closest = closest.min(x * x + y * y);
            previous = next;
        }
        (closest <= radius * radius).then_some(closest)
    }

    fn reach(self) -> f32 {
        ((self.to.x - self.from.x).abs() * 0.43).max(42.0)
    }

    pub(in crate::graph) fn bounds(self) -> Rectangle {
        let reach = self.reach();
        Rectangle {
            x: self.from.x.min(self.to.x) - reach - WIRE_PADDING,
            y: self.from.y.min(self.to.y) - WIRE_PADDING,
            width: (self.from.x - self.to.x).abs() + 2.0 * reach + 2.0 * WIRE_PADDING,
            height: (self.from.y - self.to.y).abs() + 2.0 * WIRE_PADDING,
        }
    }

    pub(in crate::graph) fn draw(self, frame: &mut Frame) {
        let bounds = self.bounds();
        let offset = Vector::new(bounds.x, bounds.y);
        let from = self.from - offset;
        let to = self.to - offset;
        let (a, b) = self.controls();
        let path = Path::new(|builder| {
            builder.move_to(from);
            builder.bezier_curve_to(a - offset, b - offset, to);
        });
        frame.stroke(
            &path,
            Stroke::default().with_color(self.color).with_width(2.0),
        );
    }
}
