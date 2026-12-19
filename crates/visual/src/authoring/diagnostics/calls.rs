//! Which function can end up running which function.
//!
//! A call is followed through everything that does not show as a call on the
//! surface: collapsed graphs and reusable macros are part of the body that
//! uses them, a call of a function can run any override of it, and a call of a
//! taken function runs a body in the document that declares it, which is
//! followed while that document is open.
//!
//! The analysis follows a bounded number of documents. Reaching the bound is
//! not silent: it is reported, because a result that did not look at every
//! document it depends on does not show that there is no cycle.

use super::Authoring;
use crate::authoring::imports::MAX_DOCUMENTS;
use crate::document::{DocumentId, GraphId};
use crate::graph::{Kind, SymbolId};

/// A function where it is declared.
type Key = (DocumentId, SymbolId);

/// How a function comes to run.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Way {
    /// Asked for, which an override can answer.
    Asked,
    /// The body of one function and no other.
    Body,
    /// Asked of the games of others, which can ask this one too.
    Sent,
}

type Run = (Key, Way);

/// The declaration that `id` stands for in `document`.
fn declared(document: &Authoring, id: SymbolId) -> Key {
    match document.symbols.taken(id) {
        Some((_, member)) => (member.origin.document, member.origin.symbol),
        None => (document.id, id),
    }
}

/// The functions called from `graph` and from every body it expands into.
fn called_from(document: &Authoring, graph: GraphId) -> Vec<Run> {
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
                Kind::Call(target) | Kind::Gather(_, target) => {
                    called.push((declared(document, target), Way::Asked))
                }
                Kind::Send(_, target) => called.push((declared(document, target), Way::Sent)),
                Kind::Parent(target) => called.push((declared(document, target), Way::Body)),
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

/// The open documents that `document` reaches through its imports, itself
/// first, and whether the bound left an open document out.
fn known<'a>(
    document: &'a Authoring,
    open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
) -> (Vec<&'a Authoring>, bool) {
    let mut known = Vec::from([document]);
    let mut left_out = false;
    let mut next = 0;
    while let Some(current) = known.get(next).copied() {
        next += 1;
        for import in &current.symbols.imports {
            let members = import.members.iter().map(|member| member.origin);
            let class = import.origin();
            for origin in members.chain(class).chain(import.lineage.iter().copied()) {
                let seen = known.iter().any(|held| held.id == origin.document);
                if seen {
                    continue;
                }
                if known.len() == MAX_DOCUMENTS {
                    // A document that is not open is a different finding: the
                    // import that needs it is reported as unavailable.
                    left_out |= open(origin.document).is_some();
                    continue;
                }
                known.extend(open(origin.document));
            }
        }
    }
    (known, left_out)
}

/// What can run next when a function runs.
pub(super) struct Calls {
    edges: Vec<(Run, Run)>,
    complete: bool,
}

impl Calls {
    pub(super) fn of<'a>(
        document: &'a Authoring,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Self {
        let mut edges = Vec::new();
        let (documents, left_out) = known(document, open);
        for source in documents {
            for function in &source.symbols.functions {
                let own = (source.id, function.id);
                let called = called_from(source, function.graph);
                edges.push(((own, Way::Asked), (own, Way::Body)));
                if function.remote.is_some_and(|remote| remote.local) {
                    edges.push(((own, Way::Sent), (own, Way::Asked)));
                }
                edges.extend(called.into_iter().map(|run| ((own, Way::Body), run)));
                if let Some(replaced) = function.overrides {
                    edges.push(((declared(source, replaced), Way::Asked), (own, Way::Asked)));
                }
            }
            let classes = source.symbols.classes.iter();
            for (stated, provider) in classes.flat_map(|class| source.owed(class.id)) {
                let run = provider.map(|provider| (declared(source, provider), Way::Asked));
                edges.extend(run.map(|run| ((declared(source, stated), Way::Asked), run)));
            }
        }
        Self {
            edges,
            complete: !left_out,
        }
    }

    /// Whether every open document that calls can lead into was looked at.
    pub(super) fn is_complete(&self) -> bool {
        self.complete
    }

    fn reaches(&self, from: Run, to: Run) -> bool {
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
        let own = ((document.id, caller.id), Way::Body);
        let back = |run: Run| self.reaches(run, own);
        match kind {
            Kind::Call(target) | Kind::Gather(_, target) => {
                back((declared(document, target), Way::Asked))
            }
            Kind::Send(_, target) => back((declared(document, target), Way::Sent)),
            Kind::Parent(target) => back((declared(document, target), Way::Body)),
            Kind::Expand(used) => {
                let reusable = symbols.expansion(used);
                let body = reusable.filter(|item| item.parent.is_none());
                body.is_some_and(|body| called_from(document, body.graph).into_iter().any(back))
            }
            _ => false,
        }
    }
}
