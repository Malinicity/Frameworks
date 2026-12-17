//! The graph as assistive technology meets it: every node with its pins, and
//! every connection as something that can be removed.

use super::{GraphView, geometry};
use crate::access::{Info, Mark, Signal};
use crate::studio::{Combine, Message};
use accesskit::Role;
use iced::advanced::widget::Operation;
use iced::{Point, Rectangle, Vector};
use visual::graph::{Edit, Endpoint, Node, PinSpec};

/// A connection end that was activated, in the revision it was offered in.
#[derive(Clone, Copy, Debug)]
pub struct PinPress {
    pub tab: crate::studio::GraphTab,
    pub revision: visual::graph::Revision,
    pub endpoint: Endpoint,
    pub output: bool,
}

/// Room around a pin's anchor that is reported as the pin.
const PIN_EXTENT: f32 = 16.0;

/// Sends one part of the description and whatever `inside` reports within it.
fn part(
    operation: &mut dyn Operation,
    bounds: Rectangle,
    info: Info,
    inside: impl FnOnce(&mut dyn Operation),
) {
    operation.custom(None, bounds, &mut Mark::open(info));
    inside(operation);
    operation.custom(None, bounds, &mut Mark::Close);
}

fn join(parts: &[&str]) -> String {
    parts.concat()
}

struct Camera {
    origin: Vector,
    zoom: f32,
}

impl Camera {
    fn point(&self, world: Point) -> Point {
        Point::new(world.x * self.zoom, world.y * self.zoom) + self.origin
    }

    fn pin(&self, node: &Node, output: bool, index: usize) -> Rectangle {
        let center = self.point(geometry::anchor(
            node,
            geometry::origin(node),
            output,
            index,
        ));
        let extent = PIN_EXTENT * self.zoom;
        Rectangle {
            x: center.x - extent / 2.0,
            y: center.y - extent / 2.0,
            width: extent,
            height: extent,
        }
    }
}

fn pin(
    view: &GraphView<'_>,
    node: &Node,
    spec: &PinSpec,
    output: bool,
    bounds: Rectangle,
    operation: &mut dyn Operation,
) {
    let endpoint = Endpoint {
        node: node.id(),
        pin: spec.pin,
    };
    let side = if output { ", output " } else { ", input " };
    let base = join(&[node.title(), side, spec.label(), ", ", spec.ty.label()]);
    let mut name = base.clone();
    let mut sources = Vec::new();
    if !output {
        for source in view.graph.sources(endpoint) {
            let Some(other) = view.graph.node(source.node) else {
                continue;
            };
            let label = other.contract().output(source.pin);
            let label = label.map_or("", PinSpec::label);
            sources.push((source, join(&[other.title(), " ", label])));
        }
        if sources.is_empty() {
            name.push_str(", not connected");
        }
        for (_, source) in &sources {
            name.push_str(", connected to ");
            name.push_str(source);
        }
    }
    let press = Message::Access(Signal::Pin(PinPress {
        tab: view.tab,
        revision: view.revision,
        endpoint,
        output,
    }));
    let info = Info::new(Role::Button).named(&name).pressing(Some(press));
    part(operation, bounds, info, |_| {});
    for (source, from) in sources {
        let name = join(&[
            "Disconnect ",
            node.title(),
            side,
            spec.label(),
            ", from ",
            &from,
        ]);
        let unlink = Message::Commit(view.tab, view.revision, Edit::Unlink(source, endpoint));
        let info = Info::new(Role::Button).named(&name).pressing(Some(unlink));
        part(operation, bounds, info, |_| {});
    }
}

/// Reports the nodes of `view`, drawn inside `bounds` through the given camera.
pub fn describe(
    view: &GraphView<'_>,
    offset: Vector,
    zoom: f32,
    bounds: Rectangle,
    operation: &mut dyn Operation,
) {
    let camera = Camera {
        origin: offset + (bounds.position() - Point::ORIGIN),
        zoom,
    };
    for frame in view.graph.frames() {
        let text = join(&["Comment: ", frame.title()]);
        operation.text(None, bounds, &text);
    }
    for node in view.graph.nodes() {
        let world = geometry::bounds(node);
        let drawn = Rectangle::new(camera.point(world.position()), world.size() * zoom);
        let group = Info::new(Role::Group).named(node.title());
        part(operation, drawn, group, |operation| {
            let name = join(&["Select ", node.title()]);
            let select = Message::SelectNode(view.tab, view.revision, node.id(), Combine::Replace);
            let mut info = Info::new(Role::CheckBox)
                .named(&name)
                .pressing(Some(select));
            info.checked = Some(view.selected.contains(&node.id()));
            part(operation, drawn, info, |_| {});
            for (index, spec) in node.inputs().iter().enumerate() {
                let at = camera.pin(node, false, index);
                pin(view, node, spec, false, at, operation);
            }
            for (index, spec) in node.outputs().iter().enumerate() {
                let at = camera.pin(node, true, index);
                pin(view, node, spec, true, at, operation);
            }
        });
    }
}
