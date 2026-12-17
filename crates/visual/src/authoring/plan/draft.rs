//! The intended end state of a refactor, before its consequences for nodes
//! are known.

use super::{Impact, Outcome};
use crate::authoring::Authoring;
use crate::document::{GraphId, NamedGraph};
use crate::graph::{GraphError, Rewrite, SymbolId};
use crate::semantic::Symbols;

#[derive(Clone, Debug)]
pub(in crate::authoring) struct Draft {
    pub symbols: Symbols,
    pub next_symbol: u32,
    pub next_graph: u32,
    /// New graphs, each with the position it takes among the others.
    pub insert: Vec<(usize, NamedGraph)>,
    pub remove: Vec<GraphId>,
    pub renames: Vec<(GraphId, Box<str>)>,
    pub rewrites: Vec<(GraphId, Rewrite)>,
    /// What the refactor already knows it takes away.
    pub impact: Impact,
    pub outcome: Outcome,
    /// The draft is a whole document that was already admitted. Its graphs and
    /// declarations are taken as they are, with no consequences derived.
    pub adopted: bool,
}

impl Draft {
    pub fn allocate(&mut self) -> Result<SymbolId, GraphError> {
        let id = SymbolId::new(self.next_symbol);
        self.next_symbol = self
            .next_symbol
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        Ok(id)
    }

    pub fn allocate_graph(&mut self) -> Result<GraphId, GraphError> {
        let id = GraphId::new(self.next_graph);
        self.next_graph = self
            .next_graph
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        Ok(id)
    }

    /// The rewrite of `graph`, created empty on first use. A graph is changed
    /// by one rewrite, whatever the draft asks of it.
    pub fn rewrite(&mut self, graph: GraphId) -> Result<&mut Rewrite, GraphError> {
        if !self.rewrites.iter().any(|(id, _)| *id == graph) {
            self.rewrites.push((graph, Rewrite::default()));
        }
        let found = self.rewrites.iter_mut().find(|(id, _)| *id == graph);
        found
            .map(|(_, rewrite)| rewrite)
            .ok_or(GraphError::StaleRevision)
    }
}

impl Authoring {
    pub(in crate::authoring) fn draft(&self) -> Draft {
        Draft {
            symbols: self.symbols.clone(),
            next_symbol: self.next_symbol,
            next_graph: self.next_graph,
            insert: Vec::new(),
            remove: Vec::new(),
            renames: Vec::new(),
            rewrites: Vec::new(),
            impact: Impact::default(),
            outcome: Outcome::default(),
            adopted: false,
        }
    }
}
