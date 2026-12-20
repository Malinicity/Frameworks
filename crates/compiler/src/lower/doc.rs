//! One document as the lowering reads it, and its graphs as lookup tables.

use super::natives::Natives;
use crate::ir::{Qual, SignalId, Ty};
use crate::refusal::Refusal;
use std::collections::BTreeMap;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{DataType, Graph, Node, NodeId, Pin, SymbolId, ValueType};
use visual::semantic::{Import, Symbols};

#[derive(Clone, Copy)]
pub(super) struct Doc<'a> {
    pub authoring: &'a Authoring,
    pub key: u128,
    pub natives: &'a Natives,
}

impl<'a> Doc<'a> {
    pub fn new(authoring: &'a Authoring, natives: &'a Natives) -> Self {
        Self {
            authoring,
            key: authoring.id().number(),
            natives,
        }
    }

    pub fn symbols(&self) -> &'a Symbols {
        self.authoring.symbols()
    }

    /// A declaration of this document, or of the engine, as the program
    /// names it.
    pub fn qual(&self, id: SymbolId) -> Qual {
        if let Some(native) = self.natives.declaration((self.key, id)) {
            return native;
        }
        match self.symbols().origin(id) {
            Some(origin) => Qual {
                document: origin.document.number(),
                id: origin.symbol,
            },
            None => Qual {
                document: self.key,
                id,
            },
        }
    }

    /// A variable, function or signal, where it is declared.
    pub fn member(&self, id: SymbolId) -> Qual {
        match self.symbols().taken(id) {
            Some((_, taken)) => Qual {
                document: taken.origin.document.number(),
                id: taken.origin.symbol,
            },
            None => self.qual(id),
        }
    }

    /// A case of an enumeration or a field of a structure, as the program
    /// names it within the one that declares it.
    pub fn part(&self, id: SymbolId) -> SymbolId {
        match self.natives.case((self.key, id)) {
            Some(native) => native,
            None => self.qual(id).id,
        }
    }

    /// A signal this document can name, with the class that declares it.
    pub fn signal(&self, id: SymbolId) -> Option<SignalId> {
        if let Some(native) = self.natives.signal((self.key, id)) {
            return Some(native);
        }
        let owner = match self.symbols().taken(id) {
            Some((import, _)) => self.class(import.id),
            None => self.qual(self.symbols().signal(id)?.owner?),
        };
        let id = self.member(id);
        Some(SignalId { owner, id })
    }

    /// The type of a reference to an instance of `class`.
    pub fn object(&self, class: SymbolId) -> Ty {
        Ty::Object(self.class(class), self.symbols().holding(class))
    }

    pub fn graph(&self, id: GraphId) -> Result<&'a Graph, Refusal> {
        let session = self.authoring.session(id);
        let session = session.ok_or(Refusal::internal("graph of a declaration is missing"))?;
        Ok(session.graph())
    }

    /// The class a reference type names, through an import when the class is
    /// declared by another document.
    pub fn class(&self, id: SymbolId) -> Qual {
        match self.symbols().import(id).and_then(Import::origin) {
            Some(origin) => Qual {
                document: origin.document.number(),
                id: origin.symbol,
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
            DataType::Object(id) => self.object(id),
            DataType::Weak(id) => Ty::Weak(self.class(id)),
            DataType::Stored(id) => Ty::Stored(self.class(id)),
            DataType::Builtin(of) => Ty::Builtin(of),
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
    /// Execution passes over a node that is turned off. One it cannot pass
    /// over, or whose values are used, is the error.
    pub fn new(graph: &'a Graph) -> Result<Self, NodeId> {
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
        let off = |id: NodeId| {
            let node = graph.node(id);
            node.filter(|node| !node.properties().enabled)
        };
        // What only a Debug build runs has no value a Release build can read.
        let development = |id: NodeId| {
            let node = graph.node(id);
            node.is_some_and(|node| node.properties().development && node.properties().enabled)
        };
        let skipped = |id: NodeId| off(id).is_some() || development(id);
        let lost = graph
            .nodes()
            .find(|node| skipped(node.id()) && node.is_step() && !node.is_passable());
        let used = source.iter().find(|(to, from)| {
            development(from.0) || (off(from.0).is_some() && off(to.0).is_none())
        });
        if let Some(id) = lost.map(Node::id).or(used.map(|(_, from)| from.0)) {
            return Err(id);
        }
        let mut passed = BTreeMap::new();
        for (from, to) in &next {
            let mut reached = Some(*to);
            // A ring of nodes that are all off leads nowhere.
            for _ in 0..next.len() {
                let Some((id, node)) = reached.and_then(|to| Some((to.0, off(to.0)?))) else {
                    break;
                };
                let further = node.way_out().and_then(|out| next.get(&(id, out)));
                reached = further.copied();
            }
            match reached {
                Some((id, _)) if off(id).is_some() => return Err(id),
                Some(to) => {
                    passed.insert(*from, to);
                }
                None => {}
            }
        }
        Ok(Self {
            graph,
            next: passed,
            source,
        })
    }
}
