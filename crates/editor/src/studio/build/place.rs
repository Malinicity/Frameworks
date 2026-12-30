//! Where in the documents of a project something is, in the author's words:
//! beside what can be clicked, and in place of the click where there is no window.

use super::compile::Part;
use super::{Line, Target};
use crate::studio::contents::{machine_part, query_title};
use crate::studio::declare::full_name;
use compiler::{Origin, PartKind, Warning};
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{NodeId, Pin, SymbolId};
use visual::semantic::PartId;

/// Say in words where each of `lines` that leads to a node or a declaration of
/// `parts` leads, as what the compiler refuses already does.
pub(super) fn placed(parts: &[Part], lines: &mut [Line]) {
    for line in lines {
        if let Some(origin) = line.target.and_then(Target::origin) {
            line.text.push_str(&place(parts, &origin));
        }
    }
}

/// [`placed`], where `lines` start with those of `warnings`: each of those says
/// its place from its own origin, which names the pin that a target does not.
pub(super) fn placed_after(parts: &[Part], warnings: &[Warning], lines: &mut [Line]) {
    for (line, warning) in lines.iter_mut().zip(warnings) {
        line.text.push_str(&place(parts, &warning.origin));
    }
    if let Some(rest) = lines.get_mut(warnings.len()..) {
        placed(parts, rest);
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

/// Add the graph and the node to `text`, and `pin` when one of its pins is to
/// blame.
pub(in crate::studio) fn node(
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
        let input = held.inputs().iter().find(|spec| spec.pin == pin);
        let output = held.outputs().iter().find(|spec| spec.pin == pin);
        let (side, spec) = match (input, output) {
            (None, Some(output)) => (" · output ", Some(output)),
            _ => (" · input ", input),
        };
        let label = spec
            .map(|spec| spec.label())
            .filter(|held| !held.is_empty());
        text.extend([side, label.map_or(pin.label(), |held| held)]);
    }
}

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

/// The name of the row of the table `origin` declares, or of the field of its
/// structure when `field`, counted from one.
pub(super) fn cell_named<'a>(
    parts: &'a [Part],
    origin: &Origin,
    field: bool,
    at: u32,
) -> Option<&'a str> {
    let Origin::Declaration { document, symbol } = origin else {
        return None;
    };
    let same = |part: &&Part| part.authoring.id().number() == *document;
    let symbols = parts.iter().find(same)?.authoring.symbols();
    let table = symbols.content(*symbol)?.table()?;
    let index = usize::try_from(at.checked_sub(1)?).ok()?;
    if field {
        let held = symbols.structure(table.of)?.fields.get(index)?;
        return Some(&held.name);
    }
    Some(&table.rows.get(index)?.name)
}

/// What the part `id` of the state machine `origin` declares is called.
pub(super) fn machine_part_named(parts: &[Part], origin: &Origin, id: u32) -> Option<String> {
    let Origin::Declaration { document, symbol } = origin else {
        return None;
    };
    let same = |part: &&Part| part.authoring.id().number() == *document;
    let symbols = parts.iter().find(same)?.authoring.symbols();
    let machine = symbols.content(*symbol)?.animation()?;
    machine_part(machine, PartId(id))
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
        Origin::State { symbol, name, .. } => {
            if let Some(tree) = full_name(&part.authoring, *symbol) {
                text.extend([" · ", &tree]);
            }
            text.extend([" · ", name]);
        }
        Origin::Part {
            symbol, part: held, ..
        } => {
            if let Some((_, said)) = part_named(&part.authoring, *symbol, *held) {
                text.extend([" · ", &said]);
            }
        }
        Origin::Glue { .. } => {}
    }
    text
}

/// What `part` of the tree or the query `symbol` is called as `authoring` has
/// it now, and the place of the state that holds it. It is found by identity,
/// so one that was moved is still named, and by place when it has none.
pub(in crate::studio) fn part_named(
    authoring: &Authoring,
    symbol: SymbolId,
    part: compiler::Part,
) -> Option<(Option<usize>, String)> {
    let held = authoring.symbols().content(symbol)?;
    let tree = full_name(authoring, symbol)?;
    let is = |at: usize, id: u32| match part.id {
        0 => at == usize::from(part.at),
        wanted => id == wanted,
    };
    let number = |at: usize| (at + 1).to_string();
    if part.kind == PartKind::Test {
        let mut tests = held.query()?.tests.iter().enumerate();
        let (at, test) = tests.find(|(at, test)| is(*at, test.id))?;
        let said = [
            &tree,
            " · test ",
            &number(at),
            " · ",
            query_title(test.what),
        ];
        return Some((None, said.concat()));
    }
    let states = held.state_tree()?.states.iter().enumerate();
    // Identities are of the whole tree; a place is one of its own state.
    let mut states = states.filter(|(at, _)| part.id != 0 || *at == usize::from(part.state));
    states.find_map(|(state, held)| {
        let (word, at) = if part.kind == PartKind::Rule {
            let mut rules = held.rules.iter().enumerate();
            let (at, _) = rules.find(|(at, rule)| is(*at, rule.id))?;
            (" · rule ", at)
        } else {
            let id = |at: usize| held.task_ids.get(at).map_or(0, |id| *id);
            let at = (0..held.tasks.len()).find(|at| is(*at, id(*at)))?;
            (" · task ", at)
        };
        let said = [&tree, " · ", &held.name, word, &number(at)];
        Some((Some(state), said.concat()))
    })
}
