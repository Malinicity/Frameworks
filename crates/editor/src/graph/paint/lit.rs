//! What a running game shows on the graph: the values of the stopped frame,
//! the dots along every wire and the nodes execution passed through. The dots
//! are drawn on their own, between the wires and the nodes.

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

pub(super) fn dots(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    wires: &BTreeMap<EdgeId, WirePaint>,
    visible: Rectangle,
) {
    let Some((lit, document)) = view.lit else {
        return;
    };
    let (graph, now) = (view.tab.graph(), Instant::now());
    let travelled = lit.travelled(now);
    let accent = theme::colors().accent;
    // What execution has been through goes last, over the dimmer rest.
    let rest = lit.idle().into_iter().flat_map(|strength| {
        let idle = wires
            .iter()
            .filter(move |(wire, _)| !lit.through(document, graph, **wire));
        idle.map(move |(_, paint)| (paint, strength))
    });
    let through = lit.wires(document, graph, now);
    let through =
        through.filter_map(|(wire, strength)| wires.get(&wire).map(|paint| (paint, strength)));
    for (paint, strength) in rest.chain(through) {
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
            // The accent is as light as an execution wire: a rim sets it apart.
            let rim = Color {
                a: strength,
                ..theme::colors().canvas
            };
            mini_quad(renderer, dot, color, Some(rim), 1.0, DOT);
        }
    }
}

pub(super) fn draw(renderer: &mut Renderer, view: &GraphView<'_>, visible: Rectangle) {
    overlay::values(renderer, view, visible);
    let Some((lit, document)) = view.lit else {
        return;
    };
    let (graph, now) = (view.tab.graph(), Instant::now());
    let accent = theme::colors().accent;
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
