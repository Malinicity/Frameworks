//! Static findings about how a document uses its declarations.
//!
//! An incomplete program is valid to author and to save. Diagnostics say what
//! it still lacks; they are computed from the document and stored nowhere.

use super::Authoring;
use crate::document::{DocumentId, GraphId};
use crate::graph::{Endpoint, Graph, GraphError, Kind, Node, NodeId, Pin, SymbolId, ValueType};
use crate::semantic::{Access, Purity};

mod calls;
mod declarations;
mod flow;

use calls::Calls;

pub(super) use declarations::{expands, suspends};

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
    UnreachableNode,
    FallThrough,
    IsolatedReturn,
    UnavailableValue,
    UnassignedLocal,
    UnassignedMember,
    EndlessLoop,
    MissingType,
    UnavailableImport,
    MissingImport,
    IncompatibleOverride,
    InaccessibleMember,
    LegacyPlaceholder,
    RecursiveMacro,
    UnconnectedTunnel,
    MissingOutputs,
    MisplacedRoot,
    MissingValue,
    SuspendingFunction,
    StaleImport,
    EffectInPure,
    MissingTarget,
    PartialRecursionCheck,
}

impl Code {
    pub const fn severity(self) -> Severity {
        match self {
            Self::RecursiveCall
            | Self::UnreachableNode
            | Self::UnavailableImport
            | Self::StaleImport
            | Self::LegacyPlaceholder => Severity::Warning,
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
            Self::UnreachableNode => "FW0010",
            Self::FallThrough => "FW0011",
            Self::IsolatedReturn => "FW0012",
            Self::UnavailableValue => "FW0013",
            Self::UnassignedLocal => "FW0014",
            Self::UnassignedMember => "FW0028",
            Self::StaleImport => "FW0029",
            Self::EffectInPure => "FW0030",
            Self::MissingTarget => "FW0031",
            Self::PartialRecursionCheck => "FW0032",
            Self::EndlessLoop => "FW0015",
            Self::MissingType => "FW0016",
            Self::UnavailableImport => "FW0017",
            Self::MissingImport => "FW0024",
            Self::IncompatibleOverride => "FW0018",
            Self::InaccessibleMember => "FW0019",
            Self::LegacyPlaceholder => "FW0020",
            Self::RecursiveMacro => "FW0021",
            Self::UnconnectedTunnel => "FW0022",
            Self::MissingOutputs => "FW0023",
            Self::MisplacedRoot => "FW0025",
            Self::MissingValue => "FW0026",
            Self::SuspendingFunction => "FW0027",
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
            Self::UnreachableNode => "Execution never reaches this node.",
            Self::FallThrough => {
                "Execution ends here without reaching a Return, but the function declares results."
            }
            Self::IsolatedReturn => "Execution never reaches this Return.",
            Self::UnavailableValue => {
                "This reads the result of a step that has not run on every path leading here."
            }
            Self::UnassignedLocal => {
                "This local variable does not start with a whole value and is not assigned on every path leading here."
            }
            Self::UnassignedMember => {
                "This member does not start with a whole value and is not assigned on every path leading here, or it is read from another object whose state is not known."
            }
            Self::StaleImport => {
                "This class has changed in its document since its members were taken. Update the import to use them as they are now."
            }
            Self::EffectInPure => {
                "This function is declared pure, so it cannot change anything outside its own locals."
            }
            Self::MissingTarget => {
                "This member belongs to an instance of its class, and the code here does not run as one. Connect the object it belongs to; a handler belongs in a function of the class."
            }
            Self::PartialRecursionCheck => {
                "This document depends on more open documents than the analysis follows, so calls that lead back here through the others were not checked. Recursion is not ruled out."
            }
            Self::EndlessLoop => "Execution that reaches this node can never leave the loop.",
            Self::MissingType => "This declaration or node uses a type that is no longer declared.",
            Self::UnavailableImport => {
                "This class is declared in another document, which is not open."
            }
            Self::MissingImport => {
                "The document this class is imported from no longer declares it."
            }
            Self::IncompatibleOverride => {
                "This function no longer has the signature of the function it overrides."
            }
            Self::InaccessibleMember => "This member is not accessible from this graph.",
            Self::LegacyPlaceholder => {
                "This placeholder is not a call. Replace it with a declared function or macro."
            }
            Self::MissingValue => {
                "This has no value yet. Give it a default, or connect the value it needs."
            }
            Self::SuspendingFunction => {
                "A function runs to completion, and this step waits. Move it to an event graph."
            }
            Self::RecursiveMacro => "This macro contains a use of itself and cannot be expanded.",
            Self::UnconnectedTunnel => "Connect a value to this output of the macro.",
            Self::MissingOutputs => "The macro declares outputs but has no Outputs node.",
            Self::MisplacedRoot => {
                "Execution does not start here. A function starts at its Entry and a macro at its Inputs."
            }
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

impl Authoring {
    /// Every finding in the document on its own, with no other document
    /// available to resolve its imports.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        self.diagnostics_with(|_| None)
    }

    /// Every finding in the document, in graph order and then node order.
    /// Imports are resolved against the documents `open` can supply.
    pub fn diagnostics_with<'a>(
        &'a self,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Vec<Diagnostic> {
        let calls = Calls::of(self, &open);
        let mut found = Vec::new();
        if let (false, Some((graph, _)), Some(import)) = (
            calls.is_complete(),
            self.graphs().next(),
            self.symbols.imports.first(),
        ) {
            found.push(Diagnostic {
                code: Code::PartialRecursionCheck,
                graph,
                node: None,
                pin: None,
                symbol: Some(import.id),
            });
        }
        for (graph, _) in self.graphs() {
            self.check_body(graph, &mut found);
            let Some(session) = self.session(graph) else {
                continue;
            };
            let mut entered = false;
            for node in session.graph().nodes() {
                let content = session.graph();
                self.check_node((graph, content), node, &calls, &mut entered, &mut found);
            }
            self.check_flow(graph, session.graph(), &mut found);
        }
        self.check_declarations(&open, &mut found);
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
        (graph, content): (GraphId, &Graph),
        node: &Node,
        calls: &Calls,
        entered: &mut bool,
        found: &mut Vec<Diagnostic>,
    ) {
        let kind = node.kind();
        let symbol = kind.mentions().next();
        let mut report = |code, pin| {
            found.push(Diagnostic {
                code,
                graph,
                node: Some(node.id()),
                pin,
                symbol,
            });
        };
        if matches!(kind, Kind::Function | Kind::Macro) {
            // An unconnected placeholder is inert; a connected one stands where
            // the author expects something to happen.
            let mut inputs = node.inputs().iter();
            let fed = |pin| {
                content.is_fed(Endpoint {
                    node: node.id(),
                    pin,
                })
            };
            if inputs.any(|spec| fed(spec.pin)) {
                report(Code::LegacyPlaceholder, None);
            }
            return;
        }
        if self.changes_in_a_pure_function(graph, kind) {
            report(Code::EffectInPure, None);
        }
        if self.waits_in_a_function(graph, kind) {
            report(Code::SuspendingFunction, None);
        }
        if let Some(value) = node.literal()
            && !self.symbols.is_complete(value)
            && content.edges().any(|link| link.from.node == node.id())
        {
            report(Code::MissingValue, None);
        }
        if !kind.is_resolved() {
            return;
        }
        match self.symbols.visible(kind, graph) {
            Ok(()) => {}
            Err(GraphError::OutOfScope) => return report(Code::OutOfScope, None),
            Err(GraphError::Inaccessible) => return report(Code::InaccessibleMember, None),
            Err(_) if kind.symbol().is_none() => return report(Code::MissingType, None),
            Err(_) => return report(Code::MissingDeclaration, None),
        }
        let symbols = &self.symbols;
        if let Some(class) = symbols.instance_of(kind)
            && !symbols.runs_as(class, graph)
            && node.incoming_from(Pin::Target).is_none()
        {
            let handles = matches!(kind, Kind::Handler(_));
            report(Code::MissingTarget, (!handles).then_some(Pin::Target));
        }
        for spec in node.inputs() {
            let supplied = self.symbols.input_default(kind, spec.pin);
            let missing = supplied.is_some_and(|value| !self.symbols.is_complete(value));
            let input = Endpoint {
                node: node.id(),
                pin: spec.pin,
            };
            if missing && !content.is_fed(input) {
                report(Code::MissingValue, Some(spec.pin));
            }
        }
        match kind {
            Kind::Set(id) => {
                if self.symbols.access(id) == Some(Access::ReadOnly) {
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
            Kind::Call(_) | Kind::Expand(_) if calls.closes(self, graph, kind) => {
                report(Code::RecursiveCall, None);
            }
            _ => {}
        }
    }

    /// Whether `kind`, placed in `graph`, gives a function declared pure an
    /// effect. What a collapsed graph holds is reported inside it.
    fn changes_in_a_pure_function(&self, graph: GraphId, kind: Kind) -> bool {
        if let Kind::Expand(used) = kind {
            let item = self.symbols.expansion(used);
            if item.is_some_and(|item| item.parent.is_some()) {
                return false;
            }
        }
        let home = self.symbols.home(graph);
        let function = self.symbols.function_of(home);
        let pure = function.is_some_and(|function| function.purity == Purity::Pure);
        pure && declarations::changes(self, kind)
    }

    /// Whether `kind`, placed in `graph`, makes a function wait. What a
    /// collapsed graph holds is reported inside it, so only the step itself
    /// and uses of reusable macros are.
    fn waits_in_a_function(&self, graph: GraphId, kind: Kind) -> bool {
        let collapsed = match kind {
            Kind::Expand(used) => {
                let item = self.symbols.expansion(used);
                item.is_some_and(|item| item.parent.is_some())
            }
            _ => false,
        };
        let home = self.symbols.home(graph);
        // A function of a class that holds handlers is an event function: what
        // waits there waits in a handler, which belongs to no caller. A path from
        // its entry that waits is refused when compiling.
        let handles = self.session(home).is_some_and(|session| {
            session
                .graph()
                .nodes()
                .any(|node| matches!(node.kind(), Kind::Handler(_)))
        });
        let events = handles
            && self
                .symbols
                .function_of(home)
                .is_some_and(|f| f.owner.is_some());
        !collapsed
            && !events
            && self.symbols.function_of(home).is_some()
            && declarations::suspends(self, kind)
    }
}
