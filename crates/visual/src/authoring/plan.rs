//! Changes to declarations, prepared and then committed as one history step.
//!
//! A plan is computed without touching the document and states what it would
//! remove, so an interface can ask before committing. Committing checks that
//! the document has not changed since, and either applies all of it or none.

use super::history::Change;
use super::{Authoring, HISTORY_RESERVE, NODE_RESERVE, Slot, StructureError};
use crate::document::{GraphId, MAX_GRAPHS, NamedGraph};
use crate::graph::{
    DataType, Endpoint, GraphError, Literal, Node, NodeId, Rewrite, Session, Staged, SymbolId,
    ValueType,
};
use crate::semantic::{Access, Scope, Symbols};
use std::sync::Arc;

/// A parameter or result as an editor proposes it. `id` names the port it
/// continues; `None` declares a new one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PortDraft {
    pub id: Option<SymbolId>,
    pub name: String,
    pub default: Literal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refactor {
    CreateVariable {
        scope: Scope,
        ty: DataType,
    },
    RenameVariable {
        id: SymbolId,
        name: String,
    },
    /// Changes the type and resets the default to that type's.
    RetypeVariable {
        id: SymbolId,
        ty: DataType,
    },
    SetDefault {
        id: SymbolId,
        value: Literal,
    },
    SetAccess {
        id: SymbolId,
        access: Access,
    },
    DeleteVariable(SymbolId),
    DuplicateVariable(SymbolId),
    CreateFunction,
    DeleteFunction(SymbolId),
    DuplicateFunction(SymbolId),
    SetSignature {
        id: SymbolId,
        inputs: Vec<PortDraft>,
        outputs: Vec<PortDraft>,
    },
    /// Declare a member variable for a data pin and connect the two through
    /// a new Get node (for an input) or Set node (for an output).
    Promote {
        graph: GraphId,
        endpoint: Endpoint,
        output: bool,
    },
}

/// What committing a plan takes away.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Impact {
    /// Nodes removed from graphs that stay.
    pub nodes: usize,
    /// Connections removed from graphs that stay.
    pub links: usize,
    pub graphs: usize,
    /// Nodes that leave with a removed function body.
    pub body_nodes: usize,
    /// Local variables that leave with a removed function.
    pub locals: usize,
}

impl Impact {
    pub const fn is_destructive(self) -> bool {
        self.nodes > 0 || self.links > 0 || self.graphs > 0
    }
}

/// What a committed plan created, for an interface to select or show.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Outcome {
    pub symbol: Option<SymbolId>,
    pub graph: Option<GraphId>,
    pub node: Option<NodeId>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    /// The opening of the document this was prepared against, and its stamp.
    instance: Arc<()>,
    stamp: u64,
    impact: Impact,
    draft: Draft,
}

impl Plan {
    pub const fn impact(&self) -> Impact {
        self.impact
    }
}

/// The intended end state, before its consequences for nodes are known.
#[derive(Clone, Debug)]
pub(super) struct Draft {
    pub symbols: Symbols,
    pub next_symbol: u32,
    pub insert: Option<(usize, NamedGraph)>,
    pub remove: Option<GraphId>,
    pub rewrites: Vec<(GraphId, Rewrite)>,
    pub outcome: Outcome,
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
}

impl Authoring {
    pub(super) fn draft(&self) -> Draft {
        Draft {
            symbols: self.symbols.clone(),
            next_symbol: self.next_symbol,
            insert: None,
            remove: None,
            rewrites: Vec::new(),
            outcome: Outcome::default(),
        }
    }

    /// Prepare `refactor` against the document as it is now. Changes nothing.
    pub fn plan(&self, refactor: &Refactor) -> Result<Plan, StructureError> {
        let draft = match refactor {
            Refactor::CreateVariable { scope, ty } => self.create_variable(*scope, *ty)?,
            Refactor::RenameVariable { id, name } => self.rename_variable(*id, name)?,
            Refactor::RetypeVariable { id, ty } => self.retype_variable(*id, *ty)?,
            Refactor::SetDefault { id, value } => self.set_default(*id, value)?,
            Refactor::SetAccess { id, access } => self.set_access(*id, *access)?,
            Refactor::DeleteVariable(id) => self.delete_variable(*id)?,
            Refactor::DuplicateVariable(id) => self.duplicate_variable(*id)?,
            Refactor::CreateFunction => self.create_function()?,
            Refactor::DeleteFunction(id) => self.delete_function(*id)?,
            Refactor::DuplicateFunction(id) => self.duplicate_function(*id)?,
            Refactor::SetSignature {
                id,
                inputs,
                outputs,
            } => self.set_signature(*id, inputs, outputs)?,
            Refactor::Promote {
                graph,
                endpoint,
                output,
            } => self.promote(*graph, *endpoint, *output)?,
        };
        self.consequences(draft)
    }

    /// The name of `graph` once `draft` is applied.
    fn name_after<'a>(&'a self, draft: &'a Draft, graph: GraphId) -> Option<&'a str> {
        if draft.remove == Some(graph) {
            return None;
        }
        match &draft.insert {
            Some((_, inserted)) if inserted.id == graph => Some(&inserted.name),
            _ => self.name(graph),
        }
    }

    /// Admit the drafted declarations and add the node and link removals they
    /// imply: nodes of removed declarations, and connections whose pin is gone
    /// or no longer has a matching type.
    fn consequences(&self, mut draft: Draft) -> Result<Plan, StructureError> {
        draft
            .symbols
            .admit(|id| self.name_after(&draft, id), draft.next_symbol)?;
        let mut impact = Impact {
            graphs: usize::from(draft.remove.is_some()),
            ..Impact::default()
        };
        if let Some(removed) = draft.remove.and_then(|body| self.symbols.function_of(body)) {
            impact.locals = self.symbols.locals(removed.id).count();
        }
        let mut rewrites = Vec::new();
        for slot in &self.slots {
            if draft.remove == Some(slot.id) {
                impact.body_nodes = slot.session.graph().nodes().count();
                continue;
            }
            let rewrite = self.rewrite_of(slot, &draft, &mut impact);
            if !rewrite.is_empty() {
                rewrites.push((slot.id, rewrite));
            }
        }
        draft.rewrites.append(&mut rewrites);
        Ok(Plan {
            instance: Arc::clone(&self.instance),
            stamp: self.stamp,
            impact,
            draft,
        })
    }

    fn rewrite_of(&self, slot: &Slot, draft: &Draft, impact: &mut Impact) -> Rewrite {
        let mut rewrite = Rewrite::default();
        let graph = slot.session.graph();
        let declared = |symbols: &Symbols, id: SymbolId| {
            symbols.variable(id).is_some() || symbols.function(id).is_some()
        };
        for node in graph.nodes() {
            let removed = node
                .kind()
                .symbol()
                .is_some_and(|id| declared(&self.symbols, id) && !declared(&draft.symbols, id));
            if removed {
                rewrite.delete.push(node.id());
            }
        }
        let resolved = |node: &Node| {
            draft
                .symbols
                .contract(node.kind(), |id| self.name_after(draft, id))
        };
        let gone = |id: NodeId| rewrite.delete.binary_search(&id).is_ok();
        for link in graph.edges() {
            if gone(link.from.node) || gone(link.to.node) {
                impact.links += 1;
                continue;
            }
            let (Some(from), Some(to)) = (graph.node(link.from.node), graph.node(link.to.node))
            else {
                continue;
            };
            if from.kind().symbol().is_none() && to.kind().symbol().is_none() {
                continue;
            }
            let output = match resolved(from) {
                Some(contract) => contract.output(link.from.pin).map(|spec| spec.ty),
                None => from.output_type(link.from.pin),
            };
            let input = match resolved(to) {
                Some(contract) => contract.input(link.to.pin).map(|spec| spec.ty),
                None => to.input_type(link.to.pin),
            };
            // A missing declaration leaves no evidence against the type of
            // its connections. A port that is gone removes them regardless.
            if let (Some(output), Some(input)) = (output, input)
                && (output == ValueType::Unknown || input == ValueType::Unknown)
            {
                continue;
            }
            if output.is_none() || output != input {
                rewrite.disconnect.push(link.to);
                impact.links += 1;
            }
        }
        impact.nodes += rewrite.delete.len();
        rewrite
    }

    /// Apply a plan as one history step. Nothing changes if it is refused.
    pub fn commit(&mut self, plan: Plan) -> Result<Outcome, StructureError> {
        if !Arc::ptr_eq(&plan.instance, &self.instance) || plan.stamp != self.stamp {
            return Err(GraphError::StaleRevision.into());
        }
        let Draft {
            symbols,
            next_symbol,
            insert,
            remove,
            rewrites,
            mut outcome,
        } = plan.draft;
        if remove.is_some() && self.slots.len() == 1 && insert.is_none() {
            return Err(StructureError::LastGraph);
        }
        let inserted = match insert {
            Some((index, named)) => Some((index, self.prepare_slot(named, &symbols)?)),
            None => None,
        };
        let removed = match remove {
            Some(graph) => Some(self.index(graph)?),
            None => None,
        };
        let next_graph = match &inserted {
            Some((_, slot)) => {
                let spent = slot.id.number().checked_add(1);
                self.next_graph.max(spent.ok_or(GraphError::Exhausted)?)
            }
            None => self.next_graph,
        };
        for slot in &self.slots {
            slot.session.admits_travel(2, None)?;
        }
        let after = self.prepare_step()?;
        self.slots
            .try_reserve(1)
            .map_err(|_| GraphError::Capacity)?;
        let mut sessions = Vec::new();
        sessions
            .try_reserve_exact(rewrites.len())
            .map_err(|_| GraphError::Capacity)?;
        // Every graph is prepared before the first one changes.
        let mut staged: Vec<Staged> = Vec::new();
        staged
            .try_reserve_exact(rewrites.len())
            .map_err(|_| GraphError::Capacity)?;
        for (graph, rewrite) in rewrites {
            let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
            if session.history_is_full() {
                return Err(GraphError::HistoryFull.into());
            }
            staged.push(session.stage(rewrite)?);
            sessions.push(graph);
        }
        for (graph, prepared) in sessions.iter().zip(staged) {
            let nodes = self.slot_mut(*graph)?.session.publish(prepared)?;
            if outcome.node.is_none() {
                outcome.node = nodes.first().copied();
            }
        }
        let mut changes = Vec::new();
        if let Some(index) = removed {
            let absent = Some(Box::new(self.slots.remove(index)));
            changes.push(Change::Presence { index, absent });
        }
        if let Some((index, slot)) = inserted {
            let index = index.min(self.slots.len());
            self.next_graph = next_graph;
            self.slots.insert(index, slot);
            changes.push(Change::Presence {
                index,
                absent: None,
            });
        }
        let previous = std::mem::replace(&mut self.symbols, symbols);
        self.next_symbol = next_symbol;
        self.push(changes, sessions, Some(previous), after);
        self.refresh();
        Ok(outcome)
    }

    fn prepare_slot(&self, named: NamedGraph, symbols: &Symbols) -> Result<Slot, StructureError> {
        if self.slots.len() >= MAX_GRAPHS {
            return Err(StructureError::TooManyGraphs);
        }
        self.admit_name(&named.name, None)?;
        let name_of = |id: GraphId| {
            if id == named.id {
                Some(&*named.name)
            } else {
                self.name(id)
            }
        };
        let session = Session::restore_with(&named.data, NODE_RESERVE, HISTORY_RESERVE, |kind| {
            symbols.contract(kind, name_of)
        })
        .map_err(|_| GraphError::Capacity)?;
        Ok(Slot {
            id: named.id,
            name: named.name,
            session,
        })
    }
}
