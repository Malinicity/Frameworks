//! Static findings about how a document uses its declarations.
//!
//! An incomplete program is valid to author and to save. Diagnostics say what
//! it still lacks; they are computed from the document and stored nowhere.

use super::Authoring;
use crate::document::GraphId;
use crate::graph::{GraphError, Kind, Node, NodeId, Pin, SymbolId, ValueType};
use crate::semantic::Access;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Code {
    MissingDeclaration,
    OutOfScope,
    ReadOnlyWrite,
    UnconnectedValue,
    UnconnectedResult,
    MissingEntry,
    DuplicateEntry,
    MissingReturn,
    RecursiveCall,
}

impl Code {
    pub const fn severity(self) -> Severity {
        match self {
            Self::RecursiveCall => Severity::Warning,
            _ => Severity::Error,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::MissingDeclaration => "FW0001",
            Self::OutOfScope => "FW0002",
            Self::ReadOnlyWrite => "FW0003",
            Self::UnconnectedValue => "FW0004",
            Self::UnconnectedResult => "FW0005",
            Self::MissingEntry => "FW0006",
            Self::DuplicateEntry => "FW0007",
            Self::MissingReturn => "FW0008",
            Self::RecursiveCall => "FW0009",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::MissingDeclaration => {
                "This node refers to a declaration the document does not have."
            }
            Self::OutOfScope => "This node uses a declaration that belongs to another function.",
            Self::ReadOnlyWrite => "This node writes a variable that is read only.",
            Self::UnconnectedValue => "Connect the value this node writes.",
            Self::UnconnectedResult => "Connect a value to this result of the function.",
            Self::MissingEntry => "The function has no entry node.",
            Self::DuplicateEntry => "The function has more than one entry node.",
            Self::MissingReturn => "The function declares results but has no Return node.",
            Self::RecursiveCall => "This call is part of a recursive cycle of functions.",
        }
    }
}

/// One finding and where it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub code: Code,
    pub graph: GraphId,
    pub node: Option<NodeId>,
    pub pin: Option<Pin>,
    pub symbol: Option<SymbolId>,
}

/// Which function's body calls which function.
type Calls = Vec<(SymbolId, SymbolId)>;

impl Authoring {
    /// Every finding in the document, in graph order and then node order.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let calls = self.calls();
        let mut found = Vec::new();
        for (graph, _) in self.graphs() {
            self.check_body(graph, &mut found);
            let Some(session) = self.session(graph) else {
                continue;
            };
            let mut entered = false;
            for node in session.graph().nodes() {
                self.check_node(graph, node, &calls, &mut entered, &mut found);
            }
        }
        found
    }

    fn check_body(&self, graph: GraphId, found: &mut Vec<Diagnostic>) {
        let (Some(function), Some(session)) =
            (self.symbols.function_of(graph), self.session(graph))
        else {
            return;
        };
        let has = |kind: Kind| session.graph().nodes().any(|node| node.kind() == kind);
        let mut report = |code| {
            found.push(Diagnostic {
                code,
                graph,
                node: None,
                pin: None,
                symbol: Some(function.id),
            });
        };
        if !has(Kind::Entry(function.id)) {
            report(Code::MissingEntry);
        }
        if !function.outputs.is_empty() && !has(Kind::Return(function.id)) {
            report(Code::MissingReturn);
        }
    }

    fn check_node(
        &self,
        graph: GraphId,
        node: &Node,
        calls: &Calls,
        entered: &mut bool,
        found: &mut Vec<Diagnostic>,
    ) {
        let kind = node.kind();
        let Some(symbol) = kind.symbol() else {
            return;
        };
        let mut report = |code, pin| {
            found.push(Diagnostic {
                code,
                graph,
                node: Some(node.id()),
                pin,
                symbol: Some(symbol),
            });
        };
        match self.symbols.visible(kind, graph) {
            Ok(()) => {}
            Err(GraphError::OutOfScope) => return report(Code::OutOfScope, None),
            Err(_) => return report(Code::MissingDeclaration, None),
        }
        match kind {
            Kind::Set(id) => {
                let variable = self.symbols.variable(id);
                if variable.is_some_and(|variable| variable.access == Access::ReadOnly) {
                    report(Code::ReadOnlyWrite, None);
                }
                if node.incoming_from(Pin::Value).is_none() {
                    report(Code::UnconnectedValue, Some(Pin::Value));
                }
            }
            Kind::Return(_) => {
                for spec in node.inputs() {
                    if spec.ty != ValueType::Execution && node.incoming_from(spec.pin).is_none() {
                        report(Code::UnconnectedResult, Some(spec.pin));
                    }
                }
            }
            Kind::Entry(_) => {
                if *entered {
                    report(Code::DuplicateEntry, None);
                }
                *entered = true;
            }
            Kind::Call(target) => {
                let caller = self.symbols.function_of(graph);
                if caller.is_some_and(|caller| reaches(calls, target, caller.id)) {
                    report(Code::RecursiveCall, None);
                }
            }
            _ => {}
        }
    }

    fn calls(&self) -> Calls {
        let mut calls = Vec::new();
        for function in &self.symbols.functions {
            let Some(session) = self.session(function.graph) else {
                continue;
            };
            for node in session.graph().nodes() {
                if let Kind::Call(target) = node.kind() {
                    calls.push((function.id, target));
                }
            }
        }
        calls
    }
}

fn reaches(calls: &Calls, from: SymbolId, to: SymbolId) -> bool {
    let mut seen = Vec::from([from]);
    let mut next = 0;
    while let Some(current) = seen.get(next).copied() {
        if current == to {
            return true;
        }
        next += 1;
        for (caller, callee) in calls {
            if *caller == current && !seen.contains(callee) {
                seen.push(*callee);
            }
        }
    }
    false
}
