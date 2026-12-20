//! What a running game shows on the graph: the values of the stopped frame,
//! and the wires and nodes execution passed through.

use super::{GraphView, WirePaint, node_bounds, overlay};
use crate::theme;
use iced::{Color, Point, Rectangle, Renderer, Size};
use overlay::mini_quad;
use std::collections::BTreeMap;
use std::time::Instant;
use visual::graph::EdgeId;

/// The space between the dots that travel along a wire.
const SPACING: f32 = 28.0;
const DOT: f32 = 3.5;

pub(super) fn draw(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    wires: &BTreeMap<EdgeId, WirePaint>,
    visible: Rectangle,
) {
    overlay::values(renderer, view, visible);
    let Some((lit, document)) = view.lit else {
        return;
    };
    let (graph, now) = (view.tab.graph(), Instant::now());
    let travelled = lit.travelled(now);
    let accent = theme::colors().accent;
    for (wire, strength) in lit.wires(document, graph, now) {
        let Some(paint) = wires.get(&wire) else {
            continue;
        };
        if !paint.shape.bounds().intersects(&visible) {
            continue;
        }
        let dots = (paint.shape.from.distance(paint.shape.to) / SPACING).clamp(3.0, 48.0);
        let color = Color {
            a: strength,
            ..accent
        };
        for step in 0..dots as u32 {
            let along = (step as f32 + travelled) / dots.floor();
            let at = paint.shape.at(along.min(1.0));
            let dot = Rectangle::new(
                Point::new(at.x - DOT, at.y - DOT),
                Size::new(DOT * 2.0, DOT * 2.0),
            );
            mini_quad(renderer, dot, color, None, 0.0, DOT);
        }
    }
    for (node, strength) in lit.nodes(document, graph, now) {
        let Some(node) = view.graph.node(node) else {
            continue;
        };
        let around = node_bounds(node).expand(3.0);
        if around.intersects(&visible) {
            let color = Color {
                a: strength,
                ..accent
            };
            mini_quad(renderer, around, Color::TRANSPARENT, Some(color), 2.0, 8.0);
        }
    }
}
