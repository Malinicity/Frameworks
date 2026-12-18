//! One document as the lowering reads it, and its graphs as lookup tables.

use crate::ir::{Qual, Ty};
use crate::refusal::Refusal;
use std::collections::BTreeMap;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{DataType, Graph, NodeId, Pin, SymbolId, ValueType};
use visual::semantic::Symbols;

#[derive(Clone, Copy)]
pub(super) struct Doc<'a> {
    pub authoring: &'a Authoring,
    pub key: u128,
}

impl<'a> Doc<'a> {
    pub fn new(authoring: &'a Authoring) -> Self {
        Self {
            authoring,
            key: authoring.id().number(),
        }
    }

    pub fn symbols(&self) -> &'a Symbols {
        self.authoring.symbols()
    }

    pub const fn qual(&self, id: SymbolId) -> Qual {
        Qual {
            document: self.key,
            id,
        }
    }

    pub fn graph(&self, id: GraphId) -> Result<&'a Graph, Refusal> {
        let session = self.authoring.session(id);
        let session = session.ok_or(Refusal::internal("graph of a declaration is missing"))?;
        Ok(session.graph())
    }

    /// The class a reference type names, through an import when the class is
    /// declared by another document.
    pub fn class(&self, id: SymbolId) -> Qual {
        match self.symbols().import(id) {
            Some(import) => Qual {
                document: import.document.number(),
                id: import.symbol,
            },
            None => self.qual(id),
        }
    }

    pub fn ty(&self, ty: DataType) -> Ty {
        match ty {
            DataType::Float => Ty::Float,
            DataType::Integer => Ty::Int,
            DataType::Boolean => Ty::Bool,
            DataType::Text => Ty::Text,
            DataType::Struct(id) => Ty::Struct(self.qual(id)),
            DataType::Enum(id) => Ty::Enum(self.qual(id)),
            DataType::Object(id) => Ty::Object(self.class(id)),
            DataType::List(of) => Ty::List(Box::new(self.ty(of.ty()))),
            DataType::Set(by) => Ty::Set(Box::new(self.ty(by.ty()))),
            DataType::Map(by, of) => {
                Ty::Map(Box::new(self.ty(by.ty())), Box::new(self.ty(of.ty())))
            }
        }
    }
}

/// The connections of one graph, keyed by the pin that owns them.
pub(super) struct View<'a> {
    pub graph: &'a Graph,
    /// An execution output to the execution input it leads to.
    pub next: BTreeMap<(NodeId, Pin), (NodeId, Pin)>,
    /// A data input to the output that feeds it.
    pub source: BTreeMap<(NodeId, Pin), (NodeId, Pin)>,
}

impl<'a> View<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        let mut next = BTreeMap::new();
        let mut source = BTreeMap::new();
        for link in graph.edges() {
            let carried = graph
                .node(link.from.node)
                .and_then(|node| node.output_type(link.from.pin));
            let from = (link.from.node, link.from.pin);
            let to = (link.to.node, link.to.pin);
            if carried == Some(ValueType::Execution) {
                next.insert(from, to);
            } else {
                source.insert(to, from);
            }
        }
        Self {
            graph,
            next,
            source,
        }
    }
}
