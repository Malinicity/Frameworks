//! Where in the documents of a project something is, in the author's words:
//! for what cannot be clicked, and beside what can.

use super::compile::{Part, part};
use super::project::Folder;
use super::{Line, Target};
use crate::studio::declare::full_name;
use compiler::Origin;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{NodeId, Pin, SymbolId};

/// The documents of the project that can be read.
pub(super) fn parts_of(folder: &Folder, cancel: &AtomicBool) -> Option<Vec<Part>> {
    let closed = folder.closed(&[], cancel).ok()?.into_iter();
    let parts = closed.filter_map(|(held, data)| part(None, folder.shown(&held.path), &data).ok());
    Some(parts.collect())
}

/// `lines` that lead to a node or a declaration, each saying which in words
/// first: without a window there is nothing to click.
pub(super) fn located(folder: &Folder, lines: Vec<Line>, cancel: &AtomicBool) -> Vec<Line> {
    let Some(parts) = parts_of(folder, cancel) else {
        return lines;
    };
    let lines = lines.into_iter().map(|mut line| {
        let origin = line.target.and_then(Target::origin);
        let told = origin.map(|origin| place(&parts, &origin));
        if let Some(told) = told.as_deref().and_then(|told| told.strip_prefix(" · ")) {
            line.text = [told, "\n", &line.text].concat();
        }
        line
    });
    lines.collect()
}

/// The name of the member or of the class of the engine `id` states.
fn stated(authoring: &Authoring, id: SymbolId) -> Option<String> {
    let symbols = authoring.symbols();
    if let Some((native, member)) = symbols.native_member(id) {
        return Some([&native.name, ".", &member.name].concat());
    }
    let owner = symbols.natives.iter().find(|native| native.id == id)?;
    Some(String::from(&*owner.name))
}

/// Add the graph and the node to `text`, and `pin` when an input of it is to
/// blame.
fn node(
    text: &mut String,
    authoring: &Authoring,
    (graph, id): (GraphId, NodeId),
    pin: Option<Pin>,
) {
    if let Some(name) = authoring.name(graph) {
        text.extend([" · ", name]);
    }
    let session = authoring.session(graph);
    let Some(held) = session.and_then(|session| session.graph().node(id)) else {
        return;
    };
    let number = id.number().to_string();
    text.extend([" · ", held.title(), " (node ", &number, ")"]);
    if let Some(pin) = pin {
        let spec = held.inputs().iter().find(|spec| spec.pin == pin);
        let label = spec
            .map(|spec| spec.label())
            .filter(|held| !held.is_empty());
        text.extend([" · input ", label.map_or(pin.label(), |held| held)]);
    }
}

/// Where `origin` is.
pub(super) fn place(parts: &[Part], origin: &Origin) -> String {
    let same = |part: &&Part| part.authoring.id().number() == origin.document();
    let mut held = parts.iter().filter(same);
    let Some(part) = held.next() else {
        return String::new();
    };
    // What the engine states is no place of a document: its name says it all.
    if let Origin::Declaration { symbol, .. } = origin
        && let Some(name) = stated(&part.authoring, *symbol)
    {
        return [" · ", &name].concat();
    }
    let mut text = [" · ", &part.name].concat();
    for other in held {
        text.extend([" and ", &other.name]);
    }
    match origin {
        // The uses it was reached through come first, as the author reads them.
        Origin::Node {
            graph,
            node: id,
            through,
            pin,
            ..
        } => {
            for used in through {
                node(&mut text, &part.authoring, (used.graph, used.node), None);
            }
            node(&mut text, &part.authoring, (*graph, *id), *pin);
        }
        Origin::Declaration { symbol, .. } => {
            if let Some(name) = full_name(&part.authoring, *symbol) {
                text.extend([" · ", &name]);
            }
        }
        Origin::Glue { .. } => {}
    }
    text
}
