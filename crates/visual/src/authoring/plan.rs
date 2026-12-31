//! Changes to declarations, prepared and then committed as one history step.
//!
//! A plan is computed without touching the document and states what it would
//! remove, so an interface can ask before committing. Committing checks that
//! the document has not changed since, and either applies all of it or none.

mod consequences;
mod draft;
mod refactor;

pub(super) use draft::Draft;
pub use refactor::{CaseDraft, Extraction, PortDraft, Refactor, TunnelDraft};

use super::history::Change;
use super::{Authoring, HISTORY_RESERVE, NODE_RESERVE, Slot, StructureError};
use crate::document::Problem;
use crate::document::{GraphId, MAX_GRAPHS, NamedGraph};
use crate::graph::{GraphError, Literal, NodeId, Session, Staged, SymbolId};
use crate::semantic::{PartId, Symbols, WidgetEdit};
use std::sync::Arc;

/// What committing a plan takes away.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Impact {
    /// Nodes removed from graphs that stay.
    pub nodes: usize,
    /// Connections removed from graphs that stay.
    pub links: usize,
    pub graphs: usize,
    /// Nodes that leave with a removed body.
    pub body_nodes: usize,
    /// Local variables that leave with a removed function.
    pub locals: usize,
    /// Stored values that lose a field, a case or an element.
    pub values: usize,
    /// Members that leave with a removed class.
    pub members: usize,
    /// Functions that stop overriding an inherited one.
    pub overrides: usize,
    /// Variables, ports and fields left with a type that is no longer declared.
    pub types: usize,
    /// Rows of tables that held values and are left with none. Each of them is
    /// counted among `values` too.
    pub emptied: usize,
}

/// A value of a table that a change takes away.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cell {
    pub table: Box<str>,
    pub row: Box<str>,
    pub field: Box<str>,
    pub value: Literal,
}

impl Impact {
    pub const fn is_destructive(self) -> bool {
        self.nodes > 0
            || self.links > 0
            || self.graphs > 0
            || self.values > 0
            || self.members > 0
            || self.overrides > 0
            || self.types > 0
    }
}

/// What a committed plan created, for an interface to select or show.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Outcome {
    pub symbol: Option<SymbolId>,
    pub graph: Option<GraphId>,
    pub node: Option<NodeId>,
    /// The control, state, transition or parameter made inside a content.
    pub part: Option<PartId>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    /// The opening of the document this was prepared against, and its stamp.
    instance: Arc<()>,
    stamp: u64,
    impact: Impact,
    cells: Vec<Cell>,
    draft: Draft,
}

impl Plan {
    pub const fn impact(&self) -> Impact {
        self.impact
    }

    /// The declarations as committing it leaves them.
    pub(super) const fn symbols_then(&self) -> &Symbols {
        &self.draft.symbols
    }

    /// What the tables of the document lose, value by value.
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }
}

impl Authoring {
    /// Prepare `refactor` against the document as it is now. Changes nothing.
    pub fn plan(&self, refactor: &Refactor) -> Result<Plan, StructureError> {
        self.consequences(self.drafted(refactor)?)
    }

    /// The declarations `refactor` would have left with a name that repeats or
    /// is not one, each with what declares it. Asked only once it was refused.
    pub fn refused_over(&self, refactor: &Refactor) -> Option<String> {
        let draft = self.drafted(refactor).ok()?;
        let name_of = |id| self.name_after(&draft, id);
        draft.symbols.said_clash(name_of)
    }

    /// The declarations and graphs `refactor` would leave, not yet admitted.
    fn drafted(&self, refactor: &Refactor) -> Result<Draft, StructureError> {
        if refactor
            .graph()
            .is_some_and(|graph| self.is_borrowed(graph))
        {
            return Err(StructureError::DeclaredElsewhere);
        }
        let mut draft = match refactor {
            Refactor::Express {
                graph,
                formula,
                position,
            } => self.express(*graph, formula, *position)?,
            Refactor::CreateVariable { scope, ty } => self.create_variable(*scope, *ty)?,
            Refactor::CreateConstant(ty) => self.create_constant(*ty)?,
            Refactor::RenameVariable { id, name } => self.rename_variable(*id, name)?,
            Refactor::RetypeVariable { id, ty } => self.retype_variable(*id, *ty)?,
            Refactor::SetDefault { id, value } => self.set_default(*id, value)?,
            Refactor::SetAccess { id, access } => self.set_access(*id, *access)?,
            Refactor::SetExport { id, export } => self.set_export(*id, export.as_deref())?,
            Refactor::DeleteVariable(id) => self.delete_variable(*id)?,
            Refactor::DuplicateVariable(id) => self.duplicate_variable(*id)?,
            Refactor::CreateFunction => self.create_function()?,
            Refactor::CreateMethod(class) => {
                self.create_member_function(*class, &self.free_symbol_name("function"))?
            }
            Refactor::Construct(class) => self.construct(*class)?,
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
            Refactor::CreateStructure => self.create_structure()?,
            Refactor::CreateEnumeration => self.create_enumeration()?,
            Refactor::CreateTable(of) => self.create_table(*of)?,
            Refactor::CreateTimeline(owner) => self.create_timeline(*owner)?,
            Refactor::CreateDialogue => self.create_dialogue()?,
            Refactor::CreateStateTree => self.create_state_tree()?,
            Refactor::CreateQuery => self.create_query()?,
            Refactor::CreateWidget => self.create_widget()?,
            Refactor::CreateAnimation => self.create_animation()?,
            Refactor::EditWidget { id, edit } => self.edit_widget(*id, edit)?,
            Refactor::NestWidget {
                id,
                parent,
                at,
                of,
                name,
                anchors,
                offsets,
            } => {
                let edit = |widget| WidgetEdit::Nest {
                    parent: *parent,
                    at: *at,
                    widget,
                    name: name.clone(),
                    anchors: *anchors,
                    offsets: *offsets,
                };
                self.nest_widget(*id, *of, name, edit)?
            }
            Refactor::EditAnimation { id, edit } => self.edit_animation(*id, edit)?,
            Refactor::CreateItems => self.create_items()?,
            Refactor::CreateQuests => self.create_quests()?,
            Refactor::CreateRules => self.create_rules()?,
            Refactor::CreateHost => self.create_host()?,
            Refactor::CompleteFields { id } => self.complete_fields(*id)?,
            Refactor::SetContent { id, what } => self.set_content(*id, what)?,
            Refactor::RenameRow {
                table,
                row,
                name,
                calculations,
            } => self.rename_row((*table, *row), name, calculations)?,
            Refactor::CreateSignal { owner } => self.create_signal(*owner)?,
            Refactor::CreateClass => self.create_class()?,
            Refactor::CreateInterface => self.create_interface()?,
            Refactor::Implement {
                class,
                interface,
                has,
            } => self.implement(*class, *interface, *has)?,
            Refactor::CreateMacro => self.create_macro()?,
            Refactor::Adopt(merged) => self.adopt(merged)?,
            Refactor::Rename { id, name } => self.rename_declaration(*id, name)?,
            Refactor::SetFields { id, fields } => self.set_fields(*id, fields)?,
            Refactor::SetRowLink { id, field, of } => self.set_row_link(*id, *field, *of)?,
            Refactor::SetCases { id, cases } => self.set_cases(*id, cases)?,
            Refactor::SetParameters { id, parameters } => self.set_parameters(*id, parameters)?,
            Refactor::SetTunnels {
                id,
                inputs,
                outputs,
            } => self.set_tunnels(*id, inputs, outputs)?,
            Refactor::Delete(id) => self.delete_declaration(*id)?,
            Refactor::Duplicate(id) => self.duplicate_declaration(*id)?,
            Refactor::SetVisibility { id, visibility } => self.set_visibility(*id, *visibility)?,
            Refactor::SetDeprecated { id, note } => self.set_deprecated(*id, note.as_deref())?,
            Refactor::SetOwner { id, owner } => self.set_owner(*id, *owner)?,
            Refactor::Reparent { class, base } => self.reparent(*class, *base)?,
            Refactor::SetAbstract { class, is_abstract } => {
                self.set_abstract(*class, *is_abstract)?
            }
            Refactor::SetAbility { class, ability } => self.set_ability(*class, *ability)?,
            Refactor::SetStart {
                class,
                member,
                value,
            } => self.set_start(*class, *member, value.as_ref())?,
            Refactor::Configure(settings) => self.configure(settings)?,
            Refactor::Extend { class, base } => self.extend(*class, base)?,
            Refactor::SetOverride { function, target } => self.set_override(*function, *target)?,
            Refactor::Override { class, inherited } => {
                self.override_inherited(*class, inherited)?
            }
            Refactor::Import {
                document,
                symbol,
                name,
            } => self.import_class(*document, Some(*symbol), name)?,
            Refactor::ImportLibrary { document, name } => {
                self.import_class(*document, None, name)?
            }
            Refactor::Borrow(loans) => self.borrow(loans)?,
            Refactor::Replace { graph, node, kind } => self.replace(*graph, *node, *kind)?,
            Refactor::Place(wanted) => self.place_asset(wanted)?,
            Refactor::Derive { name, base } => self.derive_class(name, base)?,
            Refactor::Take(offer) => self.take_native(offer)?,
            Refactor::Use(wanted) => self.use_native(wanted)?,
            Refactor::UpdateNatives(offers) => self.update_natives(offers)?,
            Refactor::Declare(native) => self.state(*native)?,
            Refactor::SetReceiver { id, receiver } => self.set_receiver(*id, *receiver)?,
            Refactor::SetDispatch { id, dispatch } => self.set_dispatch(*id, *dispatch)?,
            Refactor::SetRemote { id, remote } => self.set_remote(*id, *remote)?,
            Refactor::SetPurity { id, purity } => self.set_purity(*id, *purity)?,
            Refactor::UpdateImport { id, interface } => self.update_import(*id, interface)?,
            Refactor::Extract { graph, nodes, into } => self.extract(*graph, nodes, *into)?,
            Refactor::ExpandNode { graph, node } => self.expand_node(*graph, *node)?,
            Refactor::Split {
                graph,
                endpoint,
                output,
            } => self.split_pin(*graph, *endpoint, *output)?,
            Refactor::Recombine { graph, node } => self.recombine(*graph, *node)?,
            Refactor::ReplaceNode { graph, node, kind } => {
                self.replace_node(*graph, *node, *kind)?
            }
        };
        // A merged document is taken as it is. Every other change keeps the cells
        // of queries and trees on what they read.
        if !matches!(refactor, Refactor::Adopt(_)) {
            super::bound_names::follow(&self.symbols, &mut draft.symbols)?;
        }
        Ok(draft)
    }

    /// Apply a plan as one history step. Nothing changes if it is refused.
    pub fn commit(&mut self, plan: Plan) -> Result<Outcome, StructureError> {
        if !Arc::ptr_eq(&plan.instance, &self.instance) || plan.stamp != self.stamp {
            return Err(GraphError::StaleRevision.into());
        }
        let Draft {
            symbols,
            next_symbol,
            next_graph,
            insert,
            remove,
            renames,
            rewrites,
            impact: _,
            adopted: _,
            mut outcome,
        } = plan.draft;
        let remaining = (self.slots.len() + insert.len()).saturating_sub(remove.len());
        if remaining == 0 {
            return Err(StructureError::LastGraph);
        }
        if remaining > MAX_GRAPHS {
            return Err(StructureError::TooManyGraphs);
        }
        for graph in remove.iter().chain(renames.iter().map(|(id, _)| id)) {
            self.index(*graph)?;
        }
        let name_after = |id: GraphId| {
            let renamed = renames.iter().find(|(graph, _)| *graph == id);
            if let Some((_, name)) = renamed {
                return Some(&**name);
            }
            match insert.iter().find(|(_, named)| named.id == id) {
                Some((_, named)) => Some(&*named.name),
                None => self.name(id),
            }
        };
        let mut inserted = Vec::new();
        for (index, named) in &insert {
            let mut slot = prepare_slot(named, &symbols, &name_after)?;
            if let Some(revision) = self.latest_revision(named.id) {
                slot.session.renew_past(revision)?;
            }
            slot.session.raise_counters(self.assigned(named.id))?;
            inserted.push((*index, slot));
        }
        for slot in &self.slots {
            slot.session.admits_travel(2, None)?;
        }
        let nominals = symbols.nominals();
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
            let declared = |kind| symbols.contract(kind, name_after);
            staged.push(session.stage_with(rewrite, declared, &nominals)?);
            sessions.push(graph);
        }
        let after = self.prepare_step()?;
        self.slots
            .try_reserve(inserted.len())
            .map_err(|_| GraphError::Capacity)?;
        for (graph, prepared) in sessions.iter().zip(staged) {
            let nodes = self.slot_mut(*graph)?.session.publish(prepared)?;
            if outcome.node.is_none() {
                outcome.node = nodes.first().copied();
            }
        }
        let mut changes = Vec::new();
        for graph in remove {
            let index = self.index(graph)?;
            let absent = Some(Box::new(self.slots.remove(index)));
            changes.push(Change::Presence {
                index,
                graph,
                absent,
            });
        }
        for (graph, name) in renames {
            let slot = self.slot_mut(graph)?;
            let other = std::mem::replace(&mut slot.name, name);
            changes.push(Change::Name { graph, other });
        }
        for (index, slot) in inserted {
            let index = index.min(self.slots.len());
            let graph = slot.id;
            self.slots.insert(index, slot);
            changes.push(Change::Presence {
                index,
                graph,
                absent: None,
            });
        }
        self.next_graph = self.next_graph.max(next_graph);
        let previous = std::mem::replace(&mut self.symbols, symbols);
        self.next_symbol = next_symbol;
        self.push(changes, sessions, Some(previous), after);
        self.refresh();
        Ok(outcome)
    }
}

fn prepare_slot<'a>(
    named: &NamedGraph,
    symbols: &Symbols,
    name_of: &impl Fn(GraphId) -> Option<&'a str>,
) -> Result<Slot, StructureError> {
    let resolve = |kind| symbols.contract(kind, name_of);
    let nominals = symbols.nominals();
    let session = Session::restore_with(
        &named.data,
        NODE_RESERVE,
        HISTORY_RESERVE,
        resolve,
        &nominals,
    )
    .map_err(|error| StructureError::Candidate(Problem::Import(error)))?;
    Ok(Slot {
        id: named.id,
        name: named.name.clone(),
        session,
    })
}
