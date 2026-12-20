//! The pins of a node: part of its own geometry, and painted again over the
//! outline of a selected one.

use super::{NodePaint, pin_bit, tint};
use crate::graph::geometry::{
    EXEC_PIN_HALF, PIN_RADIUS, anchor, bounds as layout_bounds, paint_bounds,
};
use crate::theme;
use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::{Point, Renderer, Vector};
use visual::graph::{Node, ValueType};

/// One pin: a triangle for execution and a circle for data, filled when it is
/// connected and opaque inside either way.
pub(super) fn pin(frame: &mut Frame, ty: ValueType, point: Point, linked: bool, opacity: f32) {
    let execution = ty == ValueType::Execution;
    let shape = if execution {
        Path::new(|path| {
            path.move_to(Point::new(point.x - EXEC_PIN_HALF, point.y - EXEC_PIN_HALF));
            path.line_to(Point::new(point.x + EXEC_PIN_HALF, point.y));
            path.line_to(Point::new(point.x - EXEC_PIN_HALF, point.y + EXEC_PIN_HALF));
            path.close();
        })
    } else {
        Path::circle(point, PIN_RADIUS)
    };
    let fill = if linked {
        tint(ty)
    } else {
        theme::colors().node
    };
    frame.fill(&shape, fill.scale_alpha(opacity));
    frame.stroke(
        &shape,
        Stroke::default()
            .with_color(tint(ty).scale_alpha(opacity))
            .with_width(if execution { 1.4 } else { 1.7 }),
    );
}

impl NodePaint {
    /// The pins of `node` again. An outline drawn after the node would
    /// otherwise run across the pins on its sides.
    pub(in crate::graph) fn draw_pins(&self, renderer: &mut Renderer, node: &Node) {
        let area = paint_bounds(node);
        let pins = self.pins.draw(renderer, area.size(), |frame| {
            let body = layout_bounds(node);
            let corner = Point::new(body.x - area.x, body.y - area.y);
            let opacity = if node.properties().enabled { 1.0 } else { 0.45 };
            for (output, pins) in [(false, node.inputs()), (true, node.outputs())] {
                for (index, spec) in pins.iter().enumerate() {
                    let point = anchor(node, corner, output, index);
                    let linked = self.links & pin_bit(output, index) != 0;
                    pin(frame, spec.ty, point, linked, opacity);
                }
            }
        });
        renderer.with_translation(Vector::new(area.x, area.y), |renderer| {
            renderer.draw_geometry(pins);
        });
    }
}
