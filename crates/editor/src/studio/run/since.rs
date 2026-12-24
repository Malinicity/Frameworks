//! What was edited since the running game was built, node by node.
//!
//! Each document of the build is kept as it behaved then. Where it stands,
//! what it is titled and where it stops the debugger are not behaviour. A
//! document is compared again only when what it means has changed.

use crate::studio::build::Target;
use crate::studio::workspace::{Document, Workspace};
use std::collections::BTreeSet;
use visual::authoring::SessionIdentity;
use visual::document::{DocumentData, GraphId, Subject, differences};
use visual::graph::SymbolId;

struct Built {
    document: u128,
    then: DocumentData,
    /// The opening and the meaning of the document last compared.
    seen: (SessionIdentity, u64),
    nodes: BTreeSet<(GraphId, usize)>,
    declarations: BTreeSet<SymbolId>,
}

#[derive(Default)]
pub struct Since {
    held: Vec<Built>,
    /// Documents of the build that were not open: kept as they are first seen.
    closed: BTreeSet<u128>,
}

fn behaviour(document: &Document) -> Option<DocumentData> {
    let mut data = document.authoring().snapshot().ok()?;
    let nodes = data.graphs.iter_mut().flat_map(|held| &mut held.data.nodes);
    for node in nodes {
        node.title = None;
        node.properties.breakpoint = false;
        node.trigger = None;
    }
    Some(data)
}

impl Built {
    fn of(document: &Document) -> Option<Self> {
        Some(Self {
            document: document.id().number(),
            then: behaviour(document)?,
            seen: document.authoring().build_identity(),
            nodes: BTreeSet::new(),
            declarations: BTreeSet::new(),
        })
    }

    fn compare(&mut self, document: &Document) {
        let identity = document.authoring().build_identity();
        if identity == self.seen {
            return;
        }
        let Some(now) = behaviour(document) else {
            return;
        };
        self.seen = identity;
        self.nodes.clear();
        self.declarations.clear();
        for difference in differences(&self.then, &now) {
            match difference.subject {
                Subject::Node(graph, node)
                | Subject::Input(graph, node, _)
                | Subject::Output(graph, node, _) => drop(self.nodes.insert((graph, node))),
                Subject::Declaration(symbol) => drop(self.declarations.insert(symbol)),
                Subject::Settings
                | Subject::Graph(_)
                | Subject::Layout(..)
                | Subject::Frame(..) => {}
            }
        }
        // A node follows the declarations it names.
        if self.declarations.is_empty() {
            return;
        }
        for held in &now.graphs {
            for node in &held.data.nodes {
                let mut named = node.kind.mentions();
                if named.any(|symbol| self.declarations.contains(&symbol)) {
                    self.nodes.insert((held.id, node.id));
                }
            }
        }
    }
}

impl Since {
    /// Keep what a build was made from: the documents with the keys `open`,
    /// and those numbered `closed` once they are opened.
    pub(super) fn capture(
        &mut self,
        workspace: &Workspace,
        open: impl Iterator<Item = u64>,
        closed: impl Iterator<Item = u128>,
    ) {
        let found = open.filter_map(|key| workspace.get(key));
        self.held = found.filter_map(Built::of).collect();
        self.closed = closed.collect();
    }

    /// Compare the documents that changed their meaning since the last time.
    pub(super) fn refresh(&mut self, workspace: &Workspace) {
        for document in workspace.documents() {
            let number = document.id().number();
            match self.held.iter_mut().find(|held| held.document == number) {
                Some(held) => held.compare(document),
                None if self.closed.contains(&number) => self.held.extend(Built::of(document)),
                None => {}
            }
        }
    }

    fn of(&self, document: u128) -> Option<&Built> {
        self.held.iter().find(|held| held.document == document)
    }

    /// Whether what `target` leads to was edited since the build.
    pub(in crate::studio) fn stale(&self, target: Target) -> bool {
        let Some(built) = self.of(target.document()) else {
            return false;
        };
        match target {
            Target::Node { graph, node, .. } => built.nodes.contains(&(graph, node.number())),
            Target::Declaration { symbol, .. }
            | Target::Beat { symbol, .. }
            | Target::State { symbol, .. }
            | Target::Machine { symbol, .. }
            | Target::Part { symbol, .. } => built.declarations.contains(&symbol),
            Target::Graph { graph, .. } => built.nodes.iter().any(|held| held.0 == graph),
        }
    }
}
