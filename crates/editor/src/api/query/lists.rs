//! The graphs of a document, and the nodes, pins and connections of one.

use super::super::contract::{Refusal, number, object, text};
use super::super::params::Window;
use super::words::{count, end, graph, optional, pin, signed, symbol, types};
use super::{Found, missing, page};
use builder::Json;
use visual::authoring::Authoring;
use visual::document::kind_word;
use visual::graph::{Graph, Node, PinSpec, Session};
use visual::semantic::Symbols;

pub(super) fn graphs(held: &Authoring, window: Window) -> Found {
    let all: Vec<_> = held.graphs().collect();
    page(window, &all, |(id, name)| {
        let symbols = held.symbols();
        let function = symbols.function_of(*id).map(|function| function.id);
        let body = function.or_else(|| symbols.macro_of(*id).map(|item| item.id));
        let content = held.session(*id).map(Session::graph);
        let nodes = content.map_or(0, |content| content.nodes().count());
        let edges = content.map_or(0, |content| content.link_count());
        object([
            ("graph", graph(*id)),
            ("name", text(name)),
            ("nodes", count(nodes)),
            ("edges", count(edges)),
            ("body_of", body.map_or(Json::Null, symbol)),
            ("frames", Json::List(content.map_or_else(Vec::new, frames))),
        ])
    })
}

/// The comment frames of a graph, each with the nodes that move with it.
fn frames(content: &Graph) -> Vec<Json> {
    let frames = content.frames().map(|frame| {
        let rect = frame.rect();
        let members = content.frame_members(frame.id());
        let members = members.map(|node| count(node.id().number()));
        object([
            ("frame", count(frame.id().number())),
            ("title", text(frame.title())),
            ("x", signed(rect.position().x())),
            ("y", signed(rect.position().y())),
            ("width", number(rect.width().into())),
            ("height", number(rect.height().into())),
            ("nodes", Json::List(members.collect())),
        ])
    });
    frames.collect()
}

/// What every answer about a node says of it.
pub(super) fn summary(node: &Node, symbols: &Symbols) -> Vec<(String, Json)> {
    let kind = kind_word(node.kind(), &symbols.unknown);
    let mentioned = node.kind().mentions().map(symbol).collect();
    let properties = node.properties();
    let position = object([
        ("x", signed(node.position().x())),
        ("y", signed(node.position().y())),
    ]);
    let members = [
        ("node", count(node.id().number())),
        ("kind", optional(kind.as_deref())),
        ("title", text(node.title())),
        ("symbols", Json::List(mentioned)),
        ("position", position),
        ("enabled", Json::Bool(properties.enabled)),
        ("breakpoint", Json::Bool(properties.breakpoint)),
        ("development", Json::Bool(properties.development)),
    ];
    let members = members.into_iter();
    members
        .map(|(name, value)| (String::from(name), value))
        .collect()
}

pub(super) fn nodes(held: &Authoring, session: &Session, window: Window) -> Found {
    let all: Vec<_> = session.graph().nodes().collect();
    page(window, &all, |node| {
        Json::Object(summary(node, held.symbols()))
    })
}

/// One input or output, without what it is connected to.
pub(super) fn pin_members(
    node: &Node,
    spec: &PinSpec,
    direction: &str,
    symbols: &Symbols,
) -> Vec<(String, Json)> {
    let [ty, name] = types(spec.ty, symbols);
    let members = [
        ("node", count(node.id().number())),
        ("pin", pin(spec.pin, symbols)),
        ("direction", text(direction)),
        ("label", text(spec.label())),
        ty,
        name,
    ];
    let members = members.into_iter();
    members
        .map(|(name, value)| (String::from(name), value))
        .collect()
}

pub(super) fn pins(
    held: &Authoring,
    session: &Session,
    only: Option<usize>,
    window: Window,
) -> Result<Found, Refusal> {
    let nodes = session.graph().nodes();
    let nodes: Vec<_> = nodes
        .filter(|node| only.is_none_or(|only| node.id().number() == only))
        .collect();
    if only.is_some() && nodes.is_empty() {
        return Err(missing("node"));
    }
    let all: Vec<_> = nodes
        .iter()
        .flat_map(|node| {
            let inputs = node.inputs().iter().map(|spec| (*node, spec, "input"));
            let outputs = node.outputs().iter().map(|spec| (*node, spec, "output"));
            inputs.chain(outputs)
        })
        .collect();
    Ok(page(window, &all, |(node, spec, direction)| {
        Json::Object(pin_members(node, spec, direction, held.symbols()))
    }))
}

pub(super) fn edges(held: &Authoring, session: &Session, window: Window) -> Found {
    let content = session.graph();
    let all: Vec<_> = content.edges().collect();
    page(window, &all, |link| {
        let source = content.node(link.from.node);
        let carried = source.and_then(|node| node.output_type(link.from.pin));
        let symbols = held.symbols();
        let mut members = Vec::from([
            (String::from("from"), end(link.from, symbols)),
            (String::from("to"), end(link.to, symbols)),
        ]);
        if let Some(carried) = carried {
            let carried = types(carried, symbols).into_iter();
            members.extend(carried.map(|(name, value)| (String::from(name), value)));
        }
        Json::Object(members)
    })
}
