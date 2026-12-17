//! Editing the variables and functions of the document in front.
//!
//! Every change is prepared as a plan by the document. One that removes
//! nodes, connections or graphs waits for a decision; the rest commit at once.

mod actions;
mod shape;
mod state;
#[cfg(test)]
mod tests;

pub(super) use shape::PortRow;
pub(super) use state::Declarations;

use super::files::Dialog;
use super::{DockTab, Message, RightTab, Studio};
use crate::graph::CameraAction;
use iced::Task;
use visual::authoring::{Diagnostic, Extraction, Refactor, StructureError};
use visual::document::{DocumentId, GraphId};
use visual::graph::{
    DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Position, SymbolId,
};
use visual::semantic::{Access, Purity, Visibility};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NewSymbol {
    Member,
    Local(SymbolId),
    ClassMember(SymbolId),
    Function,
    Structure,
    Enumeration,
    Class,
    Signal(Option<SymbolId>),
    Macro,
}

/// One change to the signature form, which is applied as a whole.
#[derive(Clone, Debug)]
pub enum PortEdit {
    Add,
    Name(usize, String),
    Type(usize, DataType),
    Execution(usize, bool),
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
    /// Give the inspected reference variable a null default.
    Null,
    Access(Access),
    /// Declare whether the inspected function is called for its results alone.
    Purity(Purity),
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
    Visibility(Visibility),
    Owner(Option<SymbolId>),
    Base(Option<SymbolId>),
    Override(Option<SymbolId>),
    Extract(Extraction),
    Expand,
    Split(Endpoint, bool),
    Recombine,
    Replace,
    /// Refer to a public class that another open document declares.
    Import(DocumentId, SymbolId),
    /// Take the members of an imported class as that class offers them now.
    TakeMembers(SymbolId),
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
            Act::Null => self.commit_null(),
            Act::Purity(purity) => {
                if let Some(id) = self.declarations.selected() {
                    self.refactor(&Refactor::SetPurity { id, purity }, "Purity changed");
                }
            }
            Act::Access(access) => {
                if let Some(id) = self.declarations.selected() {
                    self.refactor(&Refactor::SetAccess { id, access }, "Access changed");
                }
            }
            Act::Delete(id) => self.delete_symbol(id),
            Act::Duplicate(id) => return self.duplicate_symbol(id),
            Act::Place(kind) => return self.update(Message::Add(kind)),
            Act::OpenBody(id) => {
                if let Some(graph) = self.body_graph(id) {
                    return self.go_to(graph, None);
                }
            }
            Act::Port(output, edit) => self.declarations.edit_form(output, edit),
            Act::ApplySignature => self.apply_form(),
            Act::ResetSignature => self.declarations.forget_buffers(),
            Act::References(id) => {
                self.inspect_symbol(id);
                self.dock = DockTab::References;
                self.diagnostics = true;
                return self.reset_dock_scroll();
            }
            Act::Definition => self.go_to_definition(),
            Act::Import(document, class) => self.import_class(document, class),
            Act::TakeMembers(id) => self.take_members(id),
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
            Act::Visibility(_)
            | Act::Owner(_)
            | Act::Base(_)
            | Act::Override(_)
            | Act::Extract(_)
            | Act::Expand
            | Act::Split(..)
            | Act::Recombine
            | Act::Replace => return self.structural(act),
        }
        Task::none()
    }

    fn inspect_symbol(&mut self, id: SymbolId) {
        self.select(None);
        self.declarations.select(Some(id));
        self.right = RightTab::Inspector;
        self.inspector = true;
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
        let symbols = document.authoring().symbols();
        match symbols.parse_value(variable.ty(), &self.declarations.value) {
            Ok(value) => {
                self.refactor(&Refactor::SetDefault { id, value }, "Default changed");
            }
            Err(error) => self.refuse(error.message()),
        }
    }

    fn commit_null(&mut self) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let symbols = document.authoring().symbols();
        let Some(DataType::Object(class)) = symbols.variable(id).map(|item| item.ty()) else {
            return;
        };
        let value = Literal::Null(class);
        self.refactor(&Refactor::SetDefault { id, value }, "Default changed");
    }

    /// Where a finding leads: the node it is about, the declaration of the
    /// variable it is about, or else its graph.
    pub(super) fn finding_target(&self, finding: &Diagnostic) -> Act {
        let symbols = self.workspace.document().map(|d| d.authoring().symbols());
        let variable = finding
            .symbol
            .zip(symbols)
            .and_then(|(id, symbols)| symbols.variable(id));
        match variable {
            Some(variable) if finding.node.is_none() => Act::Select(variable.id),
            _ => Act::Goto(finding.graph, finding.node),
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
        self.leave(tab);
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
            .and_then(|node| node.kind().mentions().next());
        let owner = self.workspace.document().and_then(|document| {
            let symbols = document.authoring().symbols();
            let function = symbols.function_of(self.workspace.active.graph());
            function.map(|function| function.id)
        });
        match referred.or(owner).map(|id| self.declaring(id)) {
            Some(id) => self.inspect_symbol(id),
            None => self.status = "Select a node that uses a variable or a function",
        }
    }

    /// The declaration that has its own Inspector: a field is edited as part
    /// of its structure.
    fn declaring(&self, id: SymbolId) -> SymbolId {
        let Some(document) = self.workspace.document() else {
            return id;
        };
        match document.authoring().symbols().field(id) {
            Some((structure, _)) => structure.id,
            None => id,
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
        let Some(document) = self.workspace.document() else {
            return;
        };
        let symbols = document.authoring().symbols();
        match symbols.parse_value(ty, &self.declarations.node_value) {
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
