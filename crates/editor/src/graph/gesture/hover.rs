//! What the pointer rests on while no gesture is running. It is described and
//! its connections are traced; nothing is selected or edited by it.

use super::super::context::hit_wire;
use super::super::geometry::{NodeHit, hit_node};
use super::{GraphView, Interaction};
use crate::graph::geometry::{flag_band, flag_mark};
use crate::graph::paint::trace::Caption;
use crate::studio::Message;
use iced::Point;
use iced::advanced::Shell;
use std::hash::{DefaultHasher, Hash, Hasher};
use visual::graph::{Endpoint, Link, NodeId, Revision};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Target {
    Pin(Endpoint, bool),
    Wire(Link),
    /// What the output says of a node, and a stamp of it.
    Flag(NodeId, u64),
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
            Target::Flag(..) => false,
        }
    }

    pub fn current(&self, revision: Revision) -> bool {
        self.revision == revision
    }
}

fn describe(view: &GraphView<'_>, target: Target) -> Option<String> {
    let graph = view.graph;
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
        Target::Flag(id, _) => {
            let flag = view.flags.iter().find(|flag| flag.node == id)?;
            return Some(flag.said.join("\n"));
        }
    };
    Some(parts.concat())
}

/// The node whose band or mark is at `point`, with a stamp of what is said of
/// it: what is shown changes when that does, not only when the node does.
fn flagged(view: &GraphView<'_>, point: Point) -> Option<Target> {
    view.flags.iter().rev().find_map(|flag| {
        let node = view.graph.node(flag.node)?;
        let over = flag_band(node).contains(point) || flag_mark(node).contains(point);
        over.then(|| {
            let mut stamp = DefaultHasher::new();
            flag.said.hash(&mut stamp);
            Target::Flag(flag.node, stamp.finish())
        })
    })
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
    let point = point.filter(|_| !view.popup_open);
    let hit = point.and_then(|point| hit_node(view.graph, point, radius));
    let over = hit.as_ref().map(|hit| match hit {
        NodeHit::Body(node) => node.id(),
        NodeHit::Pin(endpoint, _) => endpoint.node,
    });
    if state.over != over {
        state.over = over;
        shell.request_redraw();
    }
    let target = point.and_then(|point| {
        flagged(view, point).or_else(|| match hit {
            Some(NodeHit::Pin(endpoint, output)) => Some(Target::Pin(endpoint, output)),
            Some(NodeHit::Body(_)) => None,
            None => hit_wire(view.graph, point, radius).map(Target::Wire),
        })
    });
    let wire = match target {
        Some(Target::Wire(link)) => Some(link),
        _ => None,
    };
    super::wires::point_at(view, wire, point);
    let held = state.hover.as_ref();
    let held = held.filter(|hover| hover.current(view.revision));
    if held.map(|hover| hover.target) == target && held.is_some() == state.hover.is_some() {
        return;
    }
    state.hover = target.and_then(|target| {
        Some(Hover {
            target,
            revision: view.revision,
            caption: match target {
                Target::Flag(..) => Caption::wrapped(describe(view, target)?),
                Target::Pin(..) | Target::Wire(_) => Caption::new(describe(view, target)?),
            },
        })
    });
    shell.request_redraw();
}
