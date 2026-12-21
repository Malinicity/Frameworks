//! Cable-managed connection projection shared by painting and hit testing.
//!
//! A wire leaves its output and enters its input horizontally and runs between
//! them along right angles, the way a patch cable is dressed in a rack: every
//! corner is rounded, and the vertical run sits in one of a few lanes chosen by
//! the output's height, so wires of different outputs do not lie on top of each
//! other while the wires of one output stay together as a bundle.

use super::tint;
use crate::graph::geometry::{anchor, origin};
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Rectangle, Vector};
use visual::graph::{Graph, GraphError, Link};

const WIRE_PADDING: f32 = 4.0;
/// How far a wire runs straight out of an output and into an input.
const STUB: f32 = 22.0;
/// The largest radius of a corner; a short run gets a smaller one.
const RADIUS: f32 = 12.0;
/// Segments of one rounded corner.
const ARC_STEPS: usize = 6;
/// Lanes a vertical run may take, and the distance between two of them.
const LANES: i32 = 5;
const LANE_GAP: f32 = 4.0;
/// How far above the higher end a wire that turns back runs.
const LOOP_CLEARANCE: f32 = 36.0;
/// Least height between the ends for a turned-back wire to cross between them.
const CROSSING: f32 = 3.0 * RADIUS;
const MAX_WAYPOINTS: usize = 6;
const MAX_POINTS: usize = 2 + (MAX_WAYPOINTS - 2) * (ARC_STEPS + 1);

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::graph) struct WireShape {
    pub(in crate::graph) from: Point,
    pub(in crate::graph) to: Point,
    pub(in crate::graph) color: Color,
}

/// The corners of a wire, then the same path with its corners rounded.
struct Route {
    waypoints: [Point; MAX_WAYPOINTS],
    count: usize,
}

struct Line {
    points: [Point; MAX_POINTS],
    count: usize,
}

impl Line {
    fn points(&self) -> &[Point] {
        &self.points[..self.count]
    }

    fn push(&mut self, point: Point) {
        if let Some(slot) = self.points.get_mut(self.count) {
            *slot = point;
            self.count += 1;
        }
    }
}

fn distance(a: Point, b: Point) -> f32 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

/// The point `by` away from `from` towards `towards`.
fn toward(from: Point, towards: Point, by: f32) -> Point {
    let length = distance(from, towards);
    if length <= f32::EPSILON {
        return from;
    }
    let k = by / length;
    Point::new(
        from.x + (towards.x - from.x) * k,
        from.y + (towards.y - from.y) * k,
    )
}

impl Route {
    fn new(from: Point, to: Point) -> Self {
        let mut route = Self {
            waypoints: [from; MAX_WAYPOINTS],
            count: 0,
        };
        route.push(from);
        let slot = (from.y / 6.0).round() as i32;
        let lane = (slot.rem_euclid(LANES) - LANES / 2) as f32;
        let run = to.x - from.x;
        if run >= 2.0 * STUB {
            // The lane lies in the gap between the two ends.
            let lane_x = from.x + run * 0.5 + lane * LANE_GAP;
            route.push(Point::new(lane_x, from.y));
            route.push(Point::new(lane_x, to.y));
        } else {
            let height = (to.y - from.y).abs();
            let level = if height >= CROSSING {
                (from.y + to.y) * 0.5
            } else {
                from.y.min(to.y) - LOOP_CLEARANCE
            };
            let out = from.x + STUB + lane * LANE_GAP;
            let into = to.x - STUB - lane * LANE_GAP;
            route.push(Point::new(out, from.y));
            route.push(Point::new(out, level));
            route.push(Point::new(into, level));
            route.push(Point::new(into, to.y));
        }
        route.push(to);
        route
    }

    fn push(&mut self, point: Point) {
        if let Some(slot) = self.waypoints.get_mut(self.count) {
            *slot = point;
            self.count += 1;
        }
    }

    fn corners(&self) -> &[Point] {
        &self.waypoints[..self.count]
    }

    /// The path with each corner replaced by a curve that starts and ends on
    /// the two runs that meet there.
    fn rounded(&self) -> Line {
        let corners = self.corners();
        let mut line = Line {
            points: [Point::ORIGIN; MAX_POINTS],
            count: 0,
        };
        let (Some(first), Some(last)) = (corners.first(), corners.last()) else {
            return line;
        };
        line.push(*first);
        for window in corners.windows(3) {
            let (before, corner, after) = (window[0], window[1], window[2]);
            let radius = RADIUS
                .min(distance(before, corner) * 0.5)
                .min(distance(corner, after) * 0.5);
            if radius < 0.5 {
                line.push(corner);
                continue;
            }
            let start = toward(corner, before, radius);
            let end = toward(corner, after, radius);
            for step in 0..=ARC_STEPS {
                let t = step as f32 / ARC_STEPS as f32;
                let u = 1.0 - t;
                line.push(Point::new(
                    u * u * start.x + 2.0 * u * t * corner.x + t * t * end.x,
                    u * u * start.y + 2.0 * u * t * corner.y + t * t * end.y,
                ));
            }
        }
        line.push(*last);
        line
    }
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

    /// The point of the wire a fraction `t` of its length along, from 0 at the
    /// output to 1 at the input.
    pub(in crate::graph) fn at(self, t: f32) -> Point {
        let line = Route::new(self.from, self.to).rounded();
        let points = line.points();
        let total: f32 = points
            .windows(2)
            .map(|pair| distance(pair[0], pair[1]))
            .sum();
        let mut left = t.clamp(0.0, 1.0) * total;
        for pair in points.windows(2) {
            let length = distance(pair[0], pair[1]);
            if left <= length && length > 0.0 {
                return toward(pair[0], pair[1], left);
            }
            left -= length;
        }
        self.to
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
        let line = Route::new(self.from, self.to).rounded();
        let mut closest = f32::INFINITY;
        for pair in line.points().windows(2) {
            let (previous, next) = (pair[0], pair[1]);
            let run = next - previous;
            let delta = point - previous;
            let length = run.x * run.x + run.y * run.y;
            let projection = if length > 0.0 {
                ((delta.x * run.x + delta.y * run.y) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let x = delta.x - run.x * projection;
            let y = delta.y - run.y * projection;
            closest = closest.min(x * x + y * y);
        }
        (closest <= radius * radius).then_some(closest)
    }

    pub(in crate::graph) fn bounds(self) -> Rectangle {
        let route = Route::new(self.from, self.to);
        let (mut low, mut high) = (self.from, self.from);
        for corner in route.corners() {
            low = Point::new(low.x.min(corner.x), low.y.min(corner.y));
            high = Point::new(high.x.max(corner.x), high.y.max(corner.y));
        }
        Rectangle {
            x: low.x - WIRE_PADDING,
            y: low.y - WIRE_PADDING,
            width: high.x - low.x + 2.0 * WIRE_PADDING,
            height: high.y - low.y + 2.0 * WIRE_PADDING,
        }
    }

    pub(in crate::graph) fn draw(self, frame: &mut Frame) {
        let bounds = self.bounds();
        let offset = Vector::new(bounds.x, bounds.y);
        let line = Route::new(self.from, self.to).rounded();
        let path = Path::new(|builder| {
            for (index, point) in line.points().iter().enumerate() {
                if index == 0 {
                    builder.move_to(*point - offset);
                } else {
                    builder.line_to(*point - offset);
                }
            }
        });
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(self.color)
                .with_width(2.0)
                .with_line_join(LineJoin::Round)
                .with_line_cap(LineCap::Round),
        );
    }
}
