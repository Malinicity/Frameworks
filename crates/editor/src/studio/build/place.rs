//! Where in the documents of a project something is, in the author's words:
//! beside what can be clicked, and in place of the click where there is no window.

use super::compile::Part;
use super::{Line, Target};
use crate::studio::declare::full_name;
use compiler::Origin;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{NodeId, Pin, SymbolId};

/// Say in words where each of `lines` that leads to a node or a declaration of
/// `parts` leads, as what the compiler refuses already does.
pub(super) fn placed(parts: &[Part], lines: &mut [Line]) {
    for line in lines {
        if let Some(origin) = line.target.and_then(Target::origin) {
            line.text.push_str(&place(parts, &origin));
        }
    }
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
/// The name of the state at `at` of the tree `origin` declares.
pub(super) fn state_named<'a>(parts: &'a [Part], origin: &Origin, at: u32) -> Option<&'a str> {
    let Origin::Declaration { document, symbol } = origin else {
        return None;
    };
    let same = |part: &&Part| part.authoring.id().number() == *document;
    let held = parts
        .iter()
        .find(same)?
        .authoring
        .symbols()
        .content(*symbol)?;
    let state = held.state_tree()?.states.get(usize::try_from(at).ok()?)?;
    Some(&state.name)
}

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
        Origin::State { symbol, name, .. } => {
            if let Some(tree) = full_name(&part.authoring, *symbol) {
                text.extend([" · ", &tree]);
            }
            text.extend([" · ", name]);
        }
        Origin::Glue { .. } => {}
    }
    text
}
