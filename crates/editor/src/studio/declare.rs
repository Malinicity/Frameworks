//! Editing the variables and functions of the document in front.
//!
//! Every change is prepared as a plan by the document. One that removes
//! nodes, connections or graphs waits for a decision; the rest commit at once.

mod actions;
mod borrow;
mod carry;
mod classes;
mod exported;
mod refresh;
pub(in crate::studio) use refresh::not_taken;
mod shape;
mod state;
#[cfg(test)]
mod tests;
mod values;
pub use carry::Landing;

pub(super) use classes::ClassChange;
pub(super) use exported::{Change, Part, text_of};
pub(super) use shape::{Held, PortRow};
pub(super) use state::{Declarations, declared_name, full_name};

use super::files::Dialog;
use super::{DockTab, Message, Studio};
use crate::graph::CameraAction;
use iced::Task;
use visual::authoring::{Diagnostic, Extraction, Outcome, Refactor, StructureError};
use visual::document::{DocumentId, GraphId};
use visual::graph::{
    DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Position, SymbolId,
};
use visual::semantic::{Access, Purity, Visibility};

/// Said when a form is dropped with edits that were never applied.
pub(super) const EDITS_GONE: &str = "Edits that were not applied are gone";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NewSymbol {
    Member,
    Local(SymbolId),
    ClassMember(SymbolId),
    Function,
    Structure,
    Enumeration,
    Class,
    Interface,
    Signal(Option<SymbolId>),
    Macro,
    Table(SymbolId),
    Timeline(SymbolId),
    Dialogue,
    StateTree,
    Query,
    Widget,
    Animation,
    /// The table of the items of the game, with the structure the compiler reads.
    Items,
    /// The tables of the quests of the game.
    Quests,
    /// The tables of the attributes, tags and effects of the game.
    Rules,
    /// The tables of the bag, slots, kits, rewards, events and levels of the game.
    Host,
    /// A function the objects of this class have and nobody declares.
    Stated(SymbolId),
    /// What makes the objects of this class before they are ready.
    Construction(SymbolId),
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
    /// A variable was taken hold of, to be dragged onto the graph.
    Carry(SymbolId),
    Land(Option<Landing>),
    /// Put a node that has a meaning in the place of one that has none.
    Stand(NodeId, visual::graph::Kind),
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
    /// Mark the inspected member as no longer to be used, or take that back.
    Deprecate(bool),
    /// Type what to use instead of the inspected member.
    Note(String),
    CommitNote,
    /// Type the class that shows the functions of the document.
    Library(String),
    CommitLibrary,
    /// Leave the document out when its project is built.
    Exclude(bool),
    /// Whether the document works in the Godot editor and not in the game.
    Tool(bool),
    /// Change how Godot shows the inspected member.
    Export(Change),
    /// Declare whether the inspected function is called for its results alone.
    Purity(Purity),
    /// Change what calls a function and what it runs for.
    Function(Box<Refactor>),
    Delete(SymbolId),
    DeletePicked,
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
    /// Give the constant in front this value at once.
    ChooseNodeValue(String),
    NodeFlag(bool),
    Visibility(Visibility),
    Owner(Option<SymbolId>),
    Base(Option<SymbolId>),
    /// Change what the inspected class is to those that inherit from it, or
    /// how it starts what it inherits.
    Class(ClassChange),
    Override(Option<SymbolId>),
    Extract(Extraction),
    Expand,
    Split(Endpoint, bool),
    Recombine,
    Replace,
    /// Make the selected node another one of its family.
    Recast(Kind),
    /// Refer to a public class that another open document declares.
    Import(DocumentId, Option<SymbolId>),
    /// Take the members of an imported class as that class offers them now.
    TakeMembers(SymbolId),
    /// The same, with the types of other documents those members need.
    TakeTypes(SymbolId),
    /// Take a type or a macro of another document as it is there now.
    TakeAgain(SymbolId),
}

impl Studio {
    pub(super) fn declare(&mut self, act: Act) -> Task<Message> {
        self.declarations.error = None;
        match act {
            Act::Select(id) => {
                self.inspect_symbol(id);
                self.declarations.explored = true;
            }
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
            Act::Deprecate(marked) => self.deprecate(marked.then(Box::default)),
            Act::Note(text) => self.declarations.note = Some(text),
            Act::CommitNote => {
                if let Some(text) = self.declarations.note.take() {
                    self.deprecate(Some(Box::from(text.trim())));
                }
            }
            Act::Library(text) => self.declarations.library = Some(text),
            Act::CommitLibrary => {
                if let Some(name) = self.declarations.library.take() {
                    let library = Some(name.trim()).filter(|name| !name.is_empty());
                    self.configure(|settings| settings.library = library.map(Box::from));
                }
            }
            Act::Tool(tool) => self.configure(|settings| settings.tool = tool),
            Act::Exclude(excluded) => self.configure(|settings| settings.excluded = excluded),
            Act::Export(change) => self.export(change),
            Act::Class(change) => return self.change_class(change),
            Act::Function(change) => {
                self.refactor(&change, "Function changed");
            }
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
            Act::DeletePicked => self.delete_picked(),
            Act::Duplicate(id) => return self.duplicate_symbol(id),
            Act::Carry(id) => self.declarations.carried = Some(id),
            Act::Land(landing) => self.land(landing),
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
            Act::Import(document, symbol) => self.import(document, symbol),
            Act::TakeMembers(id) => self.take_members(id, false),
            Act::TakeTypes(id) => self.take_members(id, true),
            Act::TakeAgain(id) => self.take_again(id),
            Act::Goto(graph, node) => return self.go_to(graph, node),
            Act::Promote(endpoint, output) => self.promote(endpoint, output),
            Act::Stand(node, kind) => {
                let graph = self.workspace.active.graph();
                let replace = Refactor::Replace { graph, node, kind };
                self.refactor(&replace, "Node replaced");
            }
            Act::NodeValue(value) => self.declarations.node_value = value,
            Act::CommitNodeValue => self.commit_literal(),
            Act::ChooseNodeValue(value) => {
                self.declarations.node_value = value;
                self.commit_literal();
            }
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
            | Act::Recast(_)
            | Act::Replace => return self.structural(act),
        }
        Task::none()
    }

    /// Commit `refactor`, or ask first if it takes anything away. Returns the
    /// declaration it created or changed when it was committed at once.
    pub(super) fn refactor(
        &mut self,
        refactor: &Refactor,
        status: &'static str,
    ) -> Option<SymbolId> {
        self.refactored(refactor, status)?.symbol
    }

    /// The same, with everything the commit says it made.
    pub(super) fn refactored(
        &mut self,
        refactor: &Refactor,
        status: &'static str,
    ) -> Option<Outcome> {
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
                Some(outcome)
            }
            Err(error) => {
                self.refuse(error.message());
                None
            }
        }
    }

    pub(super) fn refuse(&mut self, message: &'static str) {
        self.status = message;
        self.declarations.error = Some(message);
    }

    /// What is inspected stays, so one can go on with it after a change or
    /// a step of history.
    pub(super) fn refresh_selection_keeping_symbol(&mut self) {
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
