//! Making the document equal to another text of itself, and what that takes
//! away. The plan of the adoption counts every graph it rebuilds as lost, so
//! what is lost is counted here from the two contents.

use super::super::contract::{Code, Refusal};
use super::batch::{Batch, refused};
use std::collections::BTreeSet;
use visual::authoring::{Impact, Refactor};
use visual::document::{DocumentData, NamedGraph};
use visual::graph::SymbolId;
use visual::semantic::Scope;

/// The variables that a function of `data` owns.
fn locals(data: &DocumentData) -> BTreeSet<SymbolId> {
    let variables = data.symbols.variables.iter();
    let local = variables.filter(|held| matches!(held.scope, Scope::Local(_)));
    local.map(|held| held.id).collect()
}

/// The nodes and connections of `old` that `new`, the same graph, lacks.
fn lost_within(old: &NamedGraph, new: &NamedGraph, lost: &mut Impact) {
    let nodes: BTreeSet<_> = new
        .data
        .nodes
        .iter()
        .map(|node| (node.id, node.kind))
        .collect();
    let gone = old.data.nodes.iter();
    lost.nodes += gone
        .filter(|node| !nodes.contains(&(node.id, node.kind)))
        .count();
    let edges: BTreeSet<_> = new
        .data
        .edges
        .iter()
        .map(|edge| (edge.from, edge.to))
        .collect();
    let gone = old.data.edges.iter();
    lost.links += gone
        .filter(|edge| !edges.contains(&(edge.from, edge.to)))
        .count();
}

/// What `before` holds and `after` does not.
fn lost(before: &DocumentData, after: &DocumentData) -> Impact {
    let mut lost = Impact::default();
    for old in &before.graphs {
        match after.graphs.iter().find(|new| new.id == old.id) {
            Some(new) => lost_within(old, new, &mut lost),
            None => {
                lost.graphs += 1;
                lost.body_nodes += old.data.nodes.len();
            }
        }
    }
    lost.locals = locals(before).difference(&locals(after)).count();
    lost
}

impl Batch<'_> {
    /// Adopt `data`, which needs to be accepted when it takes content away.
    pub(super) fn adopt(&mut self, data: DocumentData) -> Result<(), Refusal> {
        let before = self
            .held
            .snapshot()
            .map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
        let mut impact = lost(&before, &data);
        let plan = self.held.plan(&Refactor::Adopt(Box::new(data)));
        let plan = plan.map_err(refused)?;
        impact.types = plan.impact().types;
        self.accept(impact)?;
        self.held.commit(plan).map(drop).map_err(refused)
    }
}
