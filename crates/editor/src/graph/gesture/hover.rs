//! What the pointer rests on while no gesture is running. It is described and
//! its connections are traced; nothing is selected or edited by it.

use super::super::context::hit_wire;
use super::super::geometry::{NodeHit, hit_node};
use super::{GraphView, Interaction};
use crate::graph::paint::trace::Caption;
use crate::studio::Message;
use iced::Point;
use iced::advanced::Shell;
use visual::graph::{Endpoint, Graph, Link, Revision};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Target {
    Pin(Endpoint, bool),
    Wire(Link),
}

pub struct Hover {
    target: Target,
    revision: Revision,
    /// Built once when the target changes, not while it is painted.
    caption: Caption,
}

impl Hover {
    pub(in crate::graph) fn caption(&self) -> &Caption {
        &self.caption
    }

    /// Whether `link` belongs to what is hovered.
    pub fn traces(&self, link: &Link) -> bool {
        match self.target {
            Target::Pin(endpoint, true) => link.from == endpoint,
            Target::Pin(endpoint, false) => link.to == endpoint,
            Target::Wire(held) => link.id == held.id,
        }
    }

    pub fn current(&self, revision: Revision) -> bool {
        self.revision == revision
    }
}

fn describe(graph: &Graph, target: Target) -> Option<String> {
    let parts = match target {
        Target::Pin(endpoint, output) => {
            let node = graph.node(endpoint.node)?;
            let pins = if output {
                node.outputs()
            } else {
                node.inputs()
            };
            let spec = pins.iter().find(|spec| spec.pin == endpoint.pin)?;
            let side = if output { " · output" } else { " · input" };
            [spec.label(), " · ", spec.ty.label(), side]
        }
        Target::Wire(link) => {
            let from = graph.node(link.from.node)?.title();
            [from, " → ", graph.node(link.to.node)?.title(), ""]
        }
    };
    Some(parts.concat())
}

/// Follow the pointer to `point`, and ask for a redraw only when what it is
/// over has changed.
pub(super) fn track(
    state: &mut Interaction,
    view: &GraphView<'_>,
    point: Option<Point>,
    radius: f32,
    shell: &mut Shell<'_, Message>,
) {
    let target = point.filter(|_| !view.popup_open).and_then(|point| {
        match hit_node(view.graph, point, radius) {
            Some(NodeHit::Pin(endpoint, output)) => Some(Target::Pin(endpoint, output)),
            Some(NodeHit::Body(_)) => None,
            None => hit_wire(view.graph, point, radius).map(Target::Wire),
        }
    });
    let held = state.hover.as_ref();
    let held = held.filter(|hover| hover.current(view.revision));
    if held.map(|hover| hover.target) == target && held.is_some() == state.hover.is_some() {
        return;
    }
    state.hover = target.and_then(|target| {
        Some(Hover {
            target,
            revision: view.revision,
            caption: Caption::new(describe(view.graph, target)?),
        })
    });
    shell.request_redraw();
}
