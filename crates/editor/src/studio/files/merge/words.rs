//! What a merge changes, in words.

use visual::document::{DocumentData, GraphId, Loss, Subject};
use visual::graph::SymbolId;

fn graph_name(data: &DocumentData, id: GraphId) -> Option<&str> {
    let graph = data.graphs.iter().find(|graph| graph.id == id)?;
    Some(&graph.name)
}

fn declared_name(data: &DocumentData, id: SymbolId) -> Option<&str> {
    let symbols = &data.symbols;
    if let Some(item) = symbols.function(id) {
        return graph_name(data, item.graph);
    }
    if let Some(item) = symbols.expansion(id) {
        return graph_name(data, item.graph);
    }
    let name = if let Some(item) = symbols.variable(id) {
        &item.name
    } else if let Some(item) = symbols.structure(id) {
        &item.name
    } else if let Some(item) = symbols.enumeration(id) {
        &item.name
    } else if let Some(item) = symbols.signal(id) {
        &item.name
    } else if let Some(item) = symbols.class(id) {
        &item.name
    } else if let Some(item) = symbols.content(id) {
        &item.name
    } else {
        &symbols.import(id)?.name
    };
    Some(name)
}

/// Whether `subject` can be shown in `data`.
pub(in crate::studio::files) fn holds(data: &DocumentData, subject: Subject) -> bool {
    let graph = |id| data.graphs.iter().find(|graph| graph.id == id);
    match subject {
        Subject::Settings => false,
        Subject::Declaration(id) => declared_name(data, id).is_some(),
        Subject::Graph(id) | Subject::Frame(id, _) => graph(id).is_some(),
        Subject::Node(id, node)
        | Subject::Layout(id, node)
        | Subject::Input(id, node, _)
        | Subject::Output(id, node, _) => {
            let nodes = graph(id).map(|graph| graph.data.nodes.iter());
            nodes.is_some_and(|mut nodes| nodes.any(|held| held.id == node))
        }
    }
}

pub(in crate::studio::files) fn describe_loss(sides: [&DocumentData; 2], loss: Loss) -> String {
    match loss {
        Loss::Content(subject) => describe(sides, subject),
        Loss::Membership { graph, frame, node } => {
            let mut text = describe(sides, Subject::Frame(graph, frame));
            text.push_str(" no longer groups node ");
            text.push_str(&node.saturating_add(1).to_string());
            text
        }
    }
}

/// `subject` in words, named from whichever side still has it.
pub(in crate::studio::files) fn describe(sides: [&DocumentData; 2], subject: Subject) -> String {
    let [first, second] = sides;
    let graph = |id| match graph_name(first, id) {
        Some(name) => Some(name),
        None => graph_name(second, id),
    };
    let mut text = String::new();
    let part = match subject {
        Subject::Settings => return String::from("Settings of the document"),
        Subject::Declaration(id) => {
            text.push_str("Declaration ");
            let name = match declared_name(first, id) {
                Some(name) => Some(name),
                None => declared_name(second, id),
            };
            text.extend(name);
            return text;
        }
        Subject::Graph(id) => {
            text.push_str("Graph ");
            text.extend(graph(id));
            return text;
        }
        Subject::Node(id, node) => ("Node ", id, node),
        Subject::Layout(id, node) => ("Position of node ", id, node),
        Subject::Input(id, node, _) => ("Connection into node ", id, node),
        Subject::Output(id, node, _) => ("Connection out of node ", id, node),
        Subject::Frame(id, frame) => ("Frame ", id, frame),
    };
    let (what, id, index) = part;
    text.push_str(what);
    text.push_str(&index.saturating_add(1).to_string());
    text.push_str(" in ");
    text.extend(graph(id));
    text
}
