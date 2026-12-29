//! Static findings about how a document uses its declarations.
//!
//! An incomplete program is valid to author and to save. Diagnostics say what
//! it still lacks; they are computed from the document and stored nowhere.

use super::Authoring;
use crate::document::{DocumentId, GraphId};
use crate::graph::{
    Endpoint, Graph, GraphError, Kind, Literal, Node, NodeId, Pin, SymbolId, ValueType,
};
use crate::semantic::{Access, Purity};
use std::collections::BTreeSet;

mod calls;
mod code;
mod cycles;
mod declarations;
mod flow;
mod screens;
mod templates;

use calls::Calls;
pub use code::{Code, Severity};

pub(super) use declarations::{expands, suspends};

/// The member a node of `kind` uses.
const fn used(kind: Kind) -> Option<SymbolId> {
    match kind {
        Kind::Get(id) | Kind::Set(id) | Kind::Call(id) | Kind::Parent(id) | Kind::Send(_, id) => {
            Some(id)
        }
        _ => None,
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
        let deprecated = self.deprecated(&open);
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
            if self.only_states(graph, &mut found) {
                continue;
            }
            self.check_body(graph, &mut found);
            let Some(session) = self.session(graph) else {
                continue;
            };
            let mut entered = false;
            for node in session.graph().nodes() {
                let content = session.graph();
                self.check_node((graph, content), node, &calls, &mut entered, &mut found);
                if let Some(used) = used(node.kind()).filter(|id| deprecated.contains(id)) {
                    found.push(Diagnostic {
                        code: Code::DeprecatedUse,
                        graph,
                        node: Some(node.id()),
                        pin: None,
                        symbol: Some(used),
                    });
                }
            }
            self.check_flow(graph, session.graph(), &mut found);
        }
        self.check_declarations(&open, &mut found);
        self.check_screens(&mut found);
        found
    }

    /// What the author of the member `id` says of using it no more: of one
    /// declared here, or of one taken from a document that `open` supplies.
    pub fn deprecation_of<'a>(
        &'a self,
        id: SymbolId,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Option<&'a str> {
        let mut taken = self
            .symbols
            .imports
            .iter()
            .flat_map(|import| &import.members);
        match taken.find(|member| member.id == id) {
            Some(member) => {
                let source = open(member.origin.document)?;
                source.symbols.deprecation(member.origin.symbol)
            }
            None => self.symbols.deprecation(id),
        }
    }

    /// The members that their authors marked as no longer to be used.
    fn deprecated<'a>(
        &'a self,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> BTreeSet<SymbolId> {
        let symbols = &self.symbols;
        let variables = symbols.variables.iter().map(|item| item.id);
        let functions = symbols.functions.iter().map(|item| item.id);
        let taken = symbols.imports.iter().flat_map(|import| &import.members);
        let members = variables
            .chain(functions)
            .chain(taken.map(|member| member.id));
        members
            .filter(|id| self.deprecation_of(*id, open).is_some())
            .collect()
    }

    /// Whether `graph` belongs to an interface, which has nothing to run.
    fn only_states(&self, graph: GraphId, found: &mut Vec<Diagnostic>) -> bool {
        let home = self.symbols.home(graph);
        let function = self.symbols.function_of(home);
        let interface = |id| self.symbols.is_interface(id);
        let Some(function) = function.filter(|held| held.owner.is_some_and(interface)) else {
            return false;
        };
        let ends = [Kind::Entry(function.id), Kind::Return(function.id)];
        let nodes = self.session(graph).into_iter();
        let mut nodes = nodes.flat_map(|session| session.graph().nodes());
        if let Some(node) = nodes.find(|node| !ends.contains(&node.kind())) {
            found.push(Diagnostic {
                code: Code::InterfaceBody,
                graph,
                node: Some(node.id()),
                pin: None,
                symbol: Some(function.id),
            });
        }
        true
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
        if matches!(kind, Kind::Unknown(_)) {
            report(Code::UnknownNode, None);
            return;
        }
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
        if let Kind::Flow(flow) = kind
            && flow.keeps()
            && let Some(function) = self.symbols.function_of(self.symbols.home(graph))
            && function.runs_for().is_none()
        {
            report(Code::NoInstance, None);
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
        let declared = |id| self.symbols.membership(id).is_some();
        if let Kind::Send(_, asked) = kind
            && declared(asked)
            && !self.symbols.is_remote(asked)
        {
            return report(Code::UnsuitedRemote, None);
        }
        if let Kind::Service(service, _) = kind
            && service.is_tool()
            && !self.symbols.settings.tool
        {
            return report(Code::EditorOnly, None);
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
            let handles = kind.begins();
            report(Code::MissingTarget, (!handles).then_some(Pin::Target));
        }
        if let Kind::Listen(link) = kind
            && link.takes_method()
        {
            let Some(method) = link.method else {
                return report(Code::UnsuitedListener, None);
            };
            if !symbols.answers(link.signal, method) {
                report(Code::UnsuitedListener, None);
            }
            let class = symbols.membership(method).map(|(class, _)| class);
            if class.is_some_and(|class| !symbols.runs_as(class, graph))
                && node.incoming_from(Pin::Value).is_none()
            {
                report(Code::MissingTarget, Some(Pin::Value));
            }
        }
        for spec in node.inputs() {
            let supplied = self.symbols.input_default(kind, spec.pin);
            let missing = match (supplied, spec.ty) {
                (Some(value), _) => !self.symbols.is_complete(value),
                // An object or a case of an enumeration has no value of its own.
                (None, ValueType::Data(ty)) => {
                    !answered(kind, spec.pin) && !self.symbols.is_complete(&Literal::default_of(ty))
                }
                (None, _) => false,
            };
            let input = Endpoint {
                node: node.id(),
                pin: spec.pin,
            };
            let given = node.given(spec.pin);
            let missing = given.map_or(missing, |value| !self.symbols.is_complete(value));
            if missing && !content.is_fed(input) {
                report(Code::MissingValue, Some(spec.pin));
            }
        }
        if templates::unfilled(content, node) {
            report(Code::UnfilledPlaceholder, Some(Pin::Value));
        }
        match kind {
            Kind::Set(id) => {
                if self.symbols.access(id) == Some(Access::ReadOnly) {
                    report(Code::ReadOnlyWrite, None);
                }
                if !answers(node, Pin::Value) {
                    report(Code::UnconnectedValue, Some(Pin::Value));
                }
            }
            Kind::Return(_) => {
                for spec in node.inputs() {
                    if spec.ty != ValueType::Execution && !answers(node, spec.pin) {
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
            Kind::Call(_)
            | Kind::Send(..)
            | Kind::Gather(..)
            | Kind::Parent(_)
            | Kind::Expand(_)
                if calls.closes(self, graph, kind) =>
            {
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
        let handles = self
            .session(home)
            .is_some_and(|session| session.graph().nodes().any(|node| node.kind().begins()));
        let function = self.symbols.function_of(home);
        let may = function.is_some_and(|held| held.purity == Purity::Waits);
        let events = handles && function.is_some_and(|f| f.runs_for().is_some());
        !collapsed && !events && !may && function.is_some() && declarations::suspends(self, kind)
    }
}

/// Whether the input has a value, connected or written in the node.
fn answers(node: &Node, pin: Pin) -> bool {
    node.incoming_from(pin).is_some() || node.given(pin).is_some()
}

/// Whether an input of `kind` with nothing connected is the object that runs
/// the graph, or has a finding of its own.
const fn answered(kind: Kind, pin: Pin) -> bool {
    matches!(pin, Pin::Target)
        || matches!(
            (kind, pin),
            (Kind::Listen(_) | Kind::Set(_), Pin::Value) | (Kind::Return(_), _)
        )
}
