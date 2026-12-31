//! What tells which of the earliest dialects can hold a document.

use crate::document::DocumentData;
use crate::graph::{DataType, Kind, Literal, Pin};
use crate::semantic::{Purity, Scope, Visibility};

impl DocumentData {
    pub(super) fn marks_deprecated(&self) -> bool {
        let symbols = &self.symbols;
        let variables = symbols
            .variables
            .iter()
            .any(|item| item.deprecated.is_some());
        variables
            || symbols
                .functions
                .iter()
                .any(|item| item.deprecated.is_some())
    }

    pub(super) fn omits_in_release(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut nodes = graph.data.nodes.iter();
            nodes.any(|node| node.properties.development)
        })
    }

    /// Whether a node is given the object whose member it uses.
    pub(super) fn addresses_instances(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut edges = graph.data.edges.iter();
            edges.any(|edge| edge.to.1 == Pin::Target)
        })
    }

    pub(super) fn declares_purity(&self) -> bool {
        let mut functions = self.symbols.functions.iter();
        functions.any(|function| function.purity != Purity::Impure)
    }

    pub(super) fn routes_by_type(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut nodes = graph.data.nodes.iter();
            nodes.any(|node| matches!(node.kind, Kind::Relay(_)))
        })
    }

    /// Whether an import holds anything taken of its class.
    pub(super) fn takes_members(&self) -> bool {
        let mut imports = self.symbols.imports.iter();
        imports.any(|item| !item.takes_nothing())
    }

    /// Whether a type or a value anywhere in the document holds a collection
    /// inside a collection.
    pub(super) fn nests_collections(&self) -> bool {
        let typed = |kind: Kind| kind.typed().is_some_and(DataType::nests);
        self.symbols.each_default().any(Literal::nests)
            || self.graphs.iter().any(|graph| {
                graph
                    .data
                    .nodes
                    .iter()
                    .any(|node| typed(node.kind) || node.values().any(Literal::nests))
            })
    }

    /// Whether several connections arrive at one input. Only an execution
    /// input admits that.
    pub(super) fn joins_paths(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let edges = graph.data.edges.iter();
            let mut arrivals: Vec<_> = edges.map(|edge| edge.to).collect();
            arrivals.sort_unstable();
            let mut pairs = arrivals.windows(2);
            pairs.any(|pair| matches!(pair, [first, second] if first == second))
        })
    }

    pub(super) fn is_extended(&self) -> bool {
        let symbols = &self.symbols;
        let declared = !(symbols.structures.is_empty()
            && symbols.enumerations.is_empty()
            && symbols.signals.is_empty()
            && symbols.classes.is_empty()
            && symbols.imports.is_empty()
            && symbols.macros.is_empty());
        let member = symbols.variables.iter().any(|variable| {
            matches!(variable.scope, Scope::Class(_)) || variable.visibility != Visibility::Public
        });
        let function = symbols.functions.iter().any(|function| {
            function.owner.is_some()
                || function.overrides.is_some()
                || function.visibility != Visibility::Public
        });
        let older = |kind: Kind| match kind {
            Kind::Literal(ty) => ty.is_primitive(),
            Kind::Merge | Kind::Relay(_) => false,
            Kind::Get(_) | Kind::Set(_) | Kind::Call(_) | Kind::Entry(_) | Kind::Return(_) => true,
            other => !other.is_resolved(),
        };
        declared
            || member
            || function
            || !symbols.each_default().all(Literal::is_scalar)
            || self
                .graphs
                .iter()
                .any(|graph| !graph.data.nodes.iter().all(|node| older(node.kind)))
    }

    pub(super) fn is_semantic(&self) -> bool {
        let typed = |kind: Kind| !Kind::ALL.contains(&kind);
        self.next_symbol > 0
            || !self.symbols.is_empty()
            || self
                .graphs
                .iter()
                .any(|graph| graph.data.nodes.iter().any(|node| typed(node.kind)))
    }
}
