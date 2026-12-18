//! Findings about declarations themselves and about macro bodies.

use super::{Code, Diagnostic};
use crate::authoring::{Authoring, ImportedClass};
use crate::document::{DocumentId, GraphId};
use crate::graph::{Kind, Pin, SymbolId, ValueType};
use crate::semantic::{Carries, Purity, Scope};

/// Whether a use of `used` expands, directly or through other macros, into a
/// use of `target`.
pub(in crate::authoring) fn expands(
    document: &Authoring,
    used: SymbolId,
    target: SymbolId,
) -> bool {
    let mut seen = Vec::from([used]);
    let mut next = 0;
    while let Some(current) = seen.get(next).copied() {
        if current == target {
            return true;
        }
        next += 1;
        let body = document.symbols.expansion(current);
        let Some(session) = body.and_then(|item| document.session(item.graph)) else {
            continue;
        };
        for node in session.graph().nodes() {
            if let Kind::Expand(inner) = node.kind()
                && !seen.contains(&inner)
            {
                seen.push(inner);
            }
        }
    }
    false
}

impl Authoring {
    pub(super) fn check_declarations<'a>(
        &self,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
        found: &mut Vec<Diagnostic>,
    ) {
        let Some((first, _)) = self.graphs().next() else {
            return;
        };
        let symbols = &self.symbols;
        let mut report = |code, graph: GraphId, symbol: SymbolId| {
            found.push(Diagnostic {
                code,
                graph,
                node: None,
                pin: None,
                symbol: Some(symbol),
            });
        };
        for variable in &symbols.variables {
            if !symbols.declares_type(variable.ty()) {
                let graph = match variable.scope {
                    Scope::Local(owner) => symbols.function(owner).map(|owner| owner.graph),
                    _ => None,
                };
                report(
                    Code::MissingType,
                    match graph {
                        Some(graph) => graph,
                        None => first,
                    },
                    variable.id,
                );
            }
            if !variable.answered_where_read() && !symbols.is_complete(&variable.default) {
                report(Code::MissingValue, first, variable.id);
            }
        }
        for structure in &symbols.structures {
            for field in &structure.fields {
                if !symbols.declares_type(field.ty()) {
                    report(Code::MissingType, first, field.id);
                }
            }
        }
        for signal in &symbols.signals {
            for port in &signal.parameters {
                if !symbols.declares_type(port.ty()) {
                    report(Code::MissingType, first, port.id);
                }
            }
        }
        for function in &symbols.functions {
            for port in function.inputs.iter().chain(&function.outputs) {
                if !symbols.declares_type(port.ty()) {
                    report(Code::MissingType, function.graph, port.id);
                }
            }
            let target = function.overrides;
            if target.is_some_and(|target| !symbols.same_signature(function, target)) {
                report(Code::IncompatibleOverride, function.graph, function.id);
            }
        }
        for import in &symbols.imports {
            match self.imported_class(import.id, open) {
                Some(
                    ImportedClass::Unavailable
                    | ImportedClass::Resolved {
                        complete: false, ..
                    },
                ) => report(Code::UnavailableImport, first, import.id),
                Some(ImportedClass::Missing) => report(Code::MissingImport, first, import.id),
                Some(ImportedClass::Resolved { .. }) => {
                    let fresh = self.interface_of(import.id, open);
                    if fresh.is_some_and(|fresh| fresh.outdates(import)) {
                        report(Code::StaleImport, first, import.id);
                    }
                }
                None => {}
            }
        }
        for item in &symbols.macros {
            let Some(session) = self.session(item.graph) else {
                continue;
            };
            let graph = session.graph();
            let exits = graph.nodes().filter(|n| n.kind() == Kind::Outputs(item.id));
            let mut any = false;
            for node in exits {
                any = true;
                for spec in node.inputs() {
                    let data = spec.ty != ValueType::Execution;
                    if data && node.incoming_from(spec.pin).is_none() {
                        found.push(unconnected(item.graph, node.id(), spec.pin, item.id));
                    }
                }
            }
            let produces = item.outputs.iter();
            let produces = produces
                .into_iter()
                .any(|t| t.carries != Carries::Execution);
            if produces && !any {
                found.push(Diagnostic {
                    code: Code::MissingOutputs,
                    graph: item.graph,
                    node: None,
                    pin: None,
                    symbol: Some(item.id),
                });
            }
            for node in graph.nodes() {
                if let Kind::Expand(used) = node.kind()
                    && expands(self, used, item.id)
                {
                    found.push(Diagnostic {
                        code: Code::RecursiveMacro,
                        graph: item.graph,
                        node: Some(node.id()),
                        pin: None,
                        symbol: Some(used),
                    });
                }
            }
        }
    }
}

fn unconnected(
    graph: GraphId,
    node: crate::graph::NodeId,
    pin: Pin,
    symbol: SymbolId,
) -> Diagnostic {
    Diagnostic {
        code: Code::UnconnectedTunnel,
        graph,
        node: Some(node),
        pin: Some(pin),
        symbol: Some(symbol),
    }
}

/// Whether a node of `kind` is one that `direct` answers for, or a use of a
/// macro that holds one, however deep.
fn reaches_one(document: &Authoring, kind: Kind, direct: impl Fn(Kind) -> bool) -> bool {
    let Kind::Expand(used) = kind else {
        return direct(kind);
    };
    let mut seen = Vec::from([used]);
    let mut next = 0;
    while let Some(current) = seen.get(next).copied() {
        next += 1;
        let body = document.symbols.expansion(current);
        let Some(session) = body.and_then(|item| document.session(item.graph)) else {
            continue;
        };
        for node in session.graph().nodes() {
            match node.kind() {
                Kind::Expand(inner) if !seen.contains(&inner) => seen.push(inner),
                Kind::Expand(_) => {}
                held if direct(held) => return true,
                _ => {}
            }
        }
    }
    false
}

/// Whether running a node of `kind` suspends the activation it runs in.
pub(in crate::authoring) fn suspends(document: &Authoring, kind: Kind) -> bool {
    reaches_one(document, kind, |held| {
        matches!(held, Kind::Delay | Kind::Await(_))
    })
}

/// Whether running a node of `kind` can change something other than a local
/// of the function it runs in.
pub(in crate::authoring) fn changes(document: &Authoring, kind: Kind) -> bool {
    let symbols = &document.symbols;
    reaches_one(document, kind, |held| match held {
        Kind::SetHealth
        | Kind::Print
        | Kind::Death
        | Kind::Delay
        | Kind::CancelWaits
        | Kind::Await(_)
        | Kind::Emit(_) => true,
        Kind::Set(id) => {
            let variable = symbols.variable(id);
            variable.is_none_or(|found| !matches!(found.scope, Scope::Local(_)))
        }
        Kind::Call(id) => symbols.purity(id) == Some(Purity::Impure),
        _ => false,
    })
}
