//! Editing the variables and functions of the document in front.
//!
//! Every change is prepared as a plan by the document. One that removes
//! nodes, connections or graphs waits for a decision; the rest commit at once.

mod state;
#[cfg(test)]
mod tests;

pub(super) use state::{Declarations, PortRow};

use super::files::Dialog;
use super::{DockTab, Message, RightTab, Studio};
use crate::graph::CameraAction;
use iced::Task;
use visual::authoring::{PortDraft, Refactor, StructureError};
use visual::document::GraphId;
use visual::graph::{
    DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Position, SymbolId,
};
use visual::semantic::{Access, Scope};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NewSymbol {
    Member,
    Local(SymbolId),
    Function,
}

/// One change to the signature form, which is applied as a whole.
#[derive(Clone, Debug)]
pub enum PortEdit {
    Add,
    Name(usize, String),
    Type(usize, DataType),
    Value(usize, String),
    Remove(usize),
    Raise(usize),
}

#[derive(Clone, Debug)]
pub enum Act {
    Select(SymbolId),
    Create(NewSymbol),
    Name(String),
    CommitName,
    Retype(DataType),
    Value(String),
    CommitValue,
    Flag(bool),
    Access(Access),
    Delete(SymbolId),
    Duplicate(SymbolId),
    Place(Kind),
    OpenBody(SymbolId),
    /// An edit of the parameters (`false`) or the results (`true`).
    Port(bool, PortEdit),
    ApplySignature,
    ResetSignature,
    References(SymbolId),
    Definition,
    Goto(GraphId, Option<NodeId>),
    Promote(Endpoint, bool),
    NodeValue(String),
    CommitNodeValue,
    NodeFlag(bool),
}

impl Studio {
    pub(super) fn declare(&mut self, act: Act) -> Task<Message> {
        self.declarations.error = None;
        match act {
            Act::Select(id) => self.inspect_symbol(id),
            Act::Create(kind) => return self.create_symbol(kind),
            Act::Name(value) => self.declarations.name = value,
            Act::CommitName => self.rename_symbol(),
            Act::Retype(ty) => {
                if let Some(id) = self.declarations.selected() {
                    self.refactor(&Refactor::RetypeVariable { id, ty }, "Type changed");
                }
            }
            Act::Value(value) => self.declarations.value = value,
            Act::CommitValue => self.commit_default(),
            Act::Flag(flag) => {
                if let Some(id) = self.declarations.selected() {
                    let value = Literal::Boolean(flag);
                    self.refactor(&Refactor::SetDefault { id, value }, "Default changed");
                }
            }
            Act::Access(access) => {
                if let Some(id) = self.declarations.selected() {
                    self.refactor(&Refactor::SetAccess { id, access }, "Access changed");
                }
            }
            Act::Delete(id) => {
                let refactor = if self.function_graph(id).is_some() {
                    Refactor::DeleteFunction(id)
                } else {
                    Refactor::DeleteVariable(id)
                };
                self.refactor(&refactor, "Declaration deleted · Ctrl+Z restores it");
            }
            Act::Duplicate(id) => return self.duplicate_symbol(id),
            Act::Place(kind) => return self.update(Message::Add(kind)),
            Act::OpenBody(id) => {
                if let Some(graph) = self.function_graph(id) {
                    return self.go_to(graph, None);
                }
            }
            Act::Port(output, edit) => self.declarations.edit_signature(output, edit),
            Act::ApplySignature => self.apply_signature(),
            Act::ResetSignature => self.declarations.forget_buffers(),
            Act::References(id) => {
                self.inspect_symbol(id);
                self.dock = DockTab::References;
                self.diagnostics = true;
                return self.reset_dock_scroll();
            }
            Act::Definition => self.go_to_definition(),
            Act::Goto(graph, node) => return self.go_to(graph, node),
            Act::Promote(endpoint, output) => self.promote(endpoint, output),
            Act::NodeValue(value) => self.declarations.node_value = value,
            Act::CommitNodeValue => self.commit_literal(),
            Act::NodeFlag(flag) => {
                if let Some(id) = self.selected() {
                    let revision = self.session().revision();
                    self.commit(revision, Edit::Literal(id, Literal::Boolean(flag)));
                }
            }
        }
        Task::none()
    }

    fn inspect_symbol(&mut self, id: SymbolId) {
        self.select(None);
        self.declarations.select(Some(id));
        self.right = RightTab::Inspector;
        self.inspector = true;
    }

    fn function_graph(&self, id: SymbolId) -> Option<GraphId> {
        let document = self.workspace.document()?;
        let function = document.authoring().symbols().function(id)?;
        Some(function.graph)
    }

    fn create_symbol(&mut self, kind: NewSymbol) -> Task<Message> {
        let (refactor, status) = match kind {
            NewSymbol::Member => (
                Refactor::CreateVariable {
                    scope: Scope::Member,
                    ty: DataType::Integer,
                },
                "Variable created",
            ),
            NewSymbol::Local(owner) => (
                Refactor::CreateVariable {
                    scope: Scope::Local(owner),
                    ty: DataType::Integer,
                },
                "Local variable created",
            ),
            NewSymbol::Function => (Refactor::CreateFunction, "Function created"),
        };
        let Some(symbol) = self.refactor(&refactor, status) else {
            return Task::none();
        };
        let task = if kind == NewSymbol::Function {
            self.shown(status)
        } else {
            Task::none()
        };
        self.inspect_symbol(symbol);
        task
    }

    fn duplicate_symbol(&mut self, id: SymbolId) -> Task<Message> {
        let function = self.function_graph(id).is_some();
        let refactor = if function {
            Refactor::DuplicateFunction(id)
        } else {
            Refactor::DuplicateVariable(id)
        };
        let Some(copy) = self.refactor(&refactor, "Declaration duplicated") else {
            return Task::none();
        };
        let task = if function {
            self.shown("Declaration duplicated")
        } else {
            Task::none()
        };
        self.inspect_symbol(copy);
        task
    }

    /// Commit `refactor`, or ask first if it takes anything away. Returns the
    /// declaration it created or changed when it was committed at once.
    fn refactor(&mut self, refactor: &Refactor, status: &'static str) -> Option<SymbolId> {
        let key = self.workspace.active.document();
        let planned = self.workspace.document()?.plan(refactor);
        let plan = match planned {
            Ok(plan) => plan,
            Err(StructureError::Graph(GraphError::NoChange)) => {
                self.declarations.forget_buffers();
                return None;
            }
            Err(error) => {
                self.refuse(error.message());
                return None;
            }
        };
        if plan.impact().is_destructive() {
            self.files.ask(Dialog::Impact {
                key,
                plan: Box::new(plan),
            });
            return None;
        }
        match self.workspace.commit(key, plan) {
            Ok(outcome) => {
                self.status = status;
                self.declarations.forget_buffers();
                self.refresh_selection_keeping_symbol();
                outcome.symbol
            }
            Err(error) => {
                self.refuse(error.message());
                None
            }
        }
    }

    fn refuse(&mut self, message: &'static str) {
        self.status = message;
        self.declarations.error = Some(message);
    }

    fn refresh_selection_keeping_symbol(&mut self) {
        let symbol = self.declarations.selected();
        self.refresh_selection();
        self.declarations.select(symbol);
    }

    /// Commit a plan the user has confirmed, including what it removes.
    pub(super) fn confirm_impact(&mut self, key: u64, plan: visual::authoring::Plan) {
        match self.workspace.commit(key, plan) {
            Ok(_) => {
                self.status = "Change applied · Ctrl+Z restores what it removed";
                self.declarations.forget_buffers();
                self.refresh_selection_keeping_symbol();
            }
            Err(error) => self.refuse(error.message()),
        }
    }

    fn rename_symbol(&mut self) {
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let name = self.declarations.name.clone();
        let Some(graph) = self.function_graph(id) else {
            self.refactor(&Refactor::RenameVariable { id, name }, "Variable renamed");
            return;
        };
        let tab = self.workspace.active.with_graph(graph);
        match self.workspace.rename_graph(tab, &name) {
            Ok(()) => {
                self.status = "Function renamed";
                self.declarations.forget_buffers();
            }
            Err(StructureError::Graph(GraphError::NoChange)) => {}
            Err(error) => self.refuse(error.message()),
        }
    }

    fn commit_default(&mut self) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let Some(variable) = document.authoring().symbols().variable(id) else {
            return;
        };
        match Literal::parse(variable.ty(), &self.declarations.value) {
            Ok(value) => {
                self.refactor(&Refactor::SetDefault { id, value }, "Default changed");
            }
            Err(error) => self.refuse(error.message()),
        }
    }

    fn apply_signature(&mut self) {
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let Some(signature) = self.declarations.signature() else {
            return;
        };
        let drafts = |rows: &[PortRow]| -> Result<Vec<PortDraft>, &'static str> {
            rows.iter()
                .map(|row| {
                    let parsed = Literal::parse(row.ty, &row.value);
                    Ok(PortDraft {
                        id: row.id,
                        name: row.name.clone(),
                        default: parsed.map_err(|error| error.message())?,
                    })
                })
                .collect()
        };
        match (drafts(&signature.inputs), drafts(&signature.outputs)) {
            (Ok(inputs), Ok(outputs)) => {
                let refactor = Refactor::SetSignature {
                    id,
                    inputs,
                    outputs,
                };
                self.refactor(&refactor, "Signature applied");
            }
            (Err(message), _) | (_, Err(message)) => self.refuse(message),
        }
    }

    fn promote(&mut self, endpoint: Endpoint, output: bool) {
        let graph = self.workspace.active.graph();
        let refactor = Refactor::Promote {
            graph,
            endpoint,
            output,
        };
        if let Some(symbol) = self.refactor(&refactor, "Pin promoted to a variable") {
            self.inspect_symbol(symbol);
        }
    }

    fn go_to(&mut self, graph: GraphId, node: Option<NodeId>) -> Task<Message> {
        let symbol = self.declarations.selected();
        let tab = self.workspace.active.with_graph(graph);
        let moved = tab != self.workspace.active;
        self.workspace.open(tab);
        if self.workspace.active != tab {
            self.status = "That graph is no longer in the document";
            return Task::none();
        }
        let task = if moved {
            self.shown("Graph opened")
        } else {
            Task::none()
        };
        match node {
            Some(id) if self.session().graph().node(id).is_some() => {
                self.select(Some(id));
                self.camera.sequence = self.camera.sequence.saturating_add(1);
                self.camera.action = CameraAction::FrameSelection;
            }
            Some(_) => self.status = GraphError::MissingNode.message(),
            None => {}
        }
        // The list the jump came from keeps describing the same declaration.
        self.declarations.select(symbol);
        task
    }

    /// Show the declaration behind the selected node, or behind the function
    /// body in front.
    fn go_to_definition(&mut self) {
        let referred = self
            .selected()
            .and_then(|id| self.session().graph().node(id))
            .and_then(|node| node.kind().symbol());
        let owner = self.workspace.document().and_then(|document| {
            let symbols = document.authoring().symbols();
            let function = symbols.function_of(self.workspace.active.graph());
            function.map(|function| function.id)
        });
        match referred.or(owner) {
            Some(id) => self.inspect_symbol(id),
            None => self.status = "Select a node that uses a variable or a function",
        }
    }

    fn commit_literal(&mut self) {
        let Some(node) = self
            .selected()
            .and_then(|id| self.session().graph().node(id))
        else {
            return;
        };
        let Kind::Literal(ty) = node.kind() else {
            return;
        };
        let id = node.id();
        match Literal::parse(ty, &self.declarations.node_value) {
            Ok(value) if node.literal() == Some(&value) => {}
            Ok(value) => {
                let revision = self.session().revision();
                self.commit(revision, Edit::Literal(id, value));
            }
            Err(error) => self.refuse(error.message()),
        }
    }

    /// Where a new node lands when nothing chose a position for it.
    pub(super) fn next_position(&self, kind: Kind) -> Position {
        let contract = self.workspace.document().and_then(|document| {
            let authoring = document.authoring();
            let symbols = authoring.symbols();
            symbols.contract(kind, |graph| authoring.name(graph))
        });
        let contract = match &contract {
            Some(contract) => &**contract,
            None => kind.contract(),
        };
        let size = crate::graph::footprint(kind, contract);
        crate::graph::free_position(self.session().graph(), Position::new(100, 50), size)
    }
}
