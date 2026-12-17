//! Which function can end up running which function.
//!
//! A call is followed through everything that does not show as a call on the
//! surface: collapsed graphs and reusable macros are part of the body that
//! uses them, a call of a function can run any override of it, and a call of a
//! taken function runs a body in the document that declares it, which is
//! followed while that document is open.

use super::Authoring;
use crate::document::{DocumentId, GraphId};
use crate::graph::{Kind, SymbolId};
use crate::semantic::Origin;

/// Documents whose bodies one analysis follows calls into.
const MAX_DOCUMENTS: usize = 16;

/// A function where it is declared.
type Key = (DocumentId, SymbolId);

/// The declaration that `id` stands for in `document`.
fn declared(document: &Authoring, id: SymbolId) -> Key {
    match document.symbols.taken(id) {
        Some((_, member)) => (member.origin.document, member.origin.symbol),
        None => (document.id, id),
    }
}

/// The functions called from `graph` and from every body it expands into.
fn called_from(document: &Authoring, graph: GraphId) -> Vec<SymbolId> {
    let mut graphs = Vec::from([graph]);
    let mut called = Vec::new();
    let mut next = 0;
    while let Some(current) = graphs.get(next).copied() {
        next += 1;
        let Some(session) = document.session(current) else {
            continue;
        };
        for node in session.graph().nodes() {
            match node.kind() {
                Kind::Call(target) => called.push(target),
                Kind::Expand(used) => {
                    let body = document.symbols.expansion(used).map(|item| item.graph);
                    if let Some(body) = body.filter(|body| !graphs.contains(body)) {
                        graphs.push(body);
                    }
                }
                _ => {}
            }
        }
    }
    called
}

/// The open documents that `document` reaches through its imports, itself first.
fn known<'a>(
    document: &'a Authoring,
    open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
) -> Vec<&'a Authoring> {
    let mut known = Vec::from([document]);
    let mut next = 0;
    while let Some(current) = known.get(next).copied() {
        next += 1;
        for import in &current.symbols.imports {
            let members = import.members.iter().map(|member| member.origin);
            let class = Origin {
                document: import.document,
                symbol: import.symbol,
            };
            for origin in members.chain([class]).chain(import.lineage.iter().copied()) {
                let seen = known.iter().any(|held| held.id == origin.document);
                if seen || known.len() == MAX_DOCUMENTS {
                    continue;
                }
                known.extend(open(origin.document));
            }
        }
    }
    known
}

/// What can run next when a function runs.
pub(super) struct Calls {
    edges: Vec<(Key, Key)>,
}

impl Calls {
    pub(super) fn of<'a>(
        document: &'a Authoring,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Self {
        let mut edges = Vec::new();
        for source in known(document, open) {
            for function in &source.symbols.functions {
                let own = (source.id, function.id);
                let called = called_from(source, function.graph);
                edges.extend(called.into_iter().map(|id| (own, declared(source, id))));
                if let Some(replaced) = function.overrides {
                    edges.push((declared(source, replaced), own));
                }
            }
        }
        Self { edges }
    }

    fn reaches(&self, from: Key, to: Key) -> bool {
        let mut seen = Vec::from([from]);
        let mut next = 0;
        while let Some(current) = seen.get(next).copied() {
            if current == to {
                return true;
            }
            next += 1;
            for (caller, callee) in &self.edges {
                if *caller == current && !seen.contains(callee) {
                    seen.push(*callee);
                }
            }
        }
        false
    }

    /// Whether running a node of `kind`, placed in `graph`, can call back into
    /// the function that graph belongs to. A use of a collapsed graph answers
    /// no: the call is reported inside it.
    pub(super) fn closes(&self, document: &Authoring, graph: GraphId, kind: Kind) -> bool {
        let symbols = &document.symbols;
        let Some(caller) = symbols.function_of(symbols.home(graph)) else {
            return false;
        };
        let back = |id: SymbolId| self.reaches(declared(document, id), (document.id, caller.id));
        match kind {
            Kind::Call(target) => back(target),
            Kind::Expand(used) => {
                let reusable = symbols.expansion(used);
                let body = reusable.filter(|item| item.parent.is_none());
                body.is_some_and(|body| called_from(document, body.graph).into_iter().any(back))
            }
            _ => false,
        }
    }
}
