//! Creating, naming, copying and deleting declarations of every kind, and the
//! changes that start from a selection of nodes.

use super::{Act, EDITS_GONE, NewSymbol};
use crate::studio::{Message, RightTab, Studio};
use iced::Task;
use visual::authoring::{Refactor, StructureError};
use visual::document::GraphId;
use visual::graph::{DataType, GraphError, Kind, NodeId, SymbolId};
use visual::semantic::{Scope, Settings};

impl NewSymbol {
    /// What the types group offers to create, in order.
    pub const TYPES: [(&'static str, Self); 13] = [
        ("+  New structure", Self::Structure),
        ("+  New enumeration", Self::Enumeration),
        ("+  New class", Self::Class),
        ("+  New interface", Self::Interface),
        ("+  New dialogue", Self::Dialogue),
        ("+  New state tree", Self::StateTree),
        ("+  New spatial query", Self::Query),
        ("+  New widget", Self::Widget),
        ("+  New state machine", Self::Animation),
        ("+  New item table", Self::Items),
        ("+  New quest tables", Self::Quests),
        ("+  New rule tables", Self::Rules),
        ("+  New game rule tables", Self::Host),
    ];

    fn refactor(self) -> (Refactor, &'static str) {
        let variable = |scope| Refactor::CreateVariable {
            scope,
            ty: DataType::Integer,
        };
        match self {
            Self::Member => (
                Refactor::CreateConstant(DataType::Integer),
                "Constant created",
            ),
            Self::Local(owner) => (variable(Scope::Local(owner)), "Local variable created"),
            Self::ClassMember(owner) => (variable(Scope::Class(owner)), "Member created"),
            Self::Function => (Refactor::CreateFunction, "Function created"),
            Self::Structure => (Refactor::CreateStructure, "Structure created"),
            Self::Enumeration => (Refactor::CreateEnumeration, "Enumeration created"),
            Self::Class => (Refactor::CreateClass, "Class created"),
            Self::Interface => (Refactor::CreateInterface, "Interface created"),
            Self::Signal(owner) => (Refactor::CreateSignal { owner }, "Signal created"),
            Self::Table(of) => (Refactor::CreateTable(of), "Table created"),
            Self::Timeline(owner) => (Refactor::CreateTimeline(owner), "Timeline created"),
            Self::Dialogue => (Refactor::CreateDialogue, "Dialogue created"),
            Self::StateTree => (Refactor::CreateStateTree, "State tree created"),
            Self::Query => (Refactor::CreateQuery, "Query created"),
            Self::Widget => (Refactor::CreateWidget, "Widget created"),
            Self::Animation => (Refactor::CreateAnimation, "State machine created"),
            Self::Items => (Refactor::CreateItems, "Item table created"),
            Self::Quests => (Refactor::CreateQuests, "Quest tables created"),
            Self::Rules => (Refactor::CreateRules, "Rule tables created"),
            Self::Host => (Refactor::CreateHost, "Game rule tables created"),
            Self::Macro => (Refactor::CreateMacro, "Macro created"),
            Self::Stated(class) => (Refactor::Declare(class), "Function declared"),
            Self::Construction(class) => (Refactor::Construct(class), "Construction created"),
        }
    }
}

impl Studio {
    pub(super) fn inspect_symbol(&mut self, id: SymbolId) {
        let lost = self.drops_edits(Some(id));
        self.select(None);
        self.declarations.select(Some(id));
        self.right = RightTab::Inspector;
        self.inspector = true;
        if lost {
            self.status = EDITS_GONE;
        }
    }

    /// Whether inspecting `next` drops what was typed in a form and never applied.
    pub(in crate::studio) fn drops_edits(&self, next: Option<SymbolId>) -> bool {
        self.workspace.document().is_some_and(|document| {
            let symbols = document.authoring().symbols();
            self.declarations.loses(symbols, next)
        })
    }

    /// Change what the document states about itself.
    /// Say of the inspected member what `note` says: nothing takes it back.
    pub(super) fn deprecate(&mut self, note: Option<Box<str>>) {
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let held = self
            .workspace
            .document()
            .map(|document| document.authoring());
        let said = held.and_then(|authoring| authoring.symbols().deprecation(id));
        if said != note.as_deref() {
            self.refactor(&Refactor::SetDeprecated { id, note }, "Deprecation changed");
        }
    }

    pub(super) fn configure(&mut self, change: impl FnOnce(&mut Settings)) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let mut settings = document.authoring().symbols().settings.clone();
        change(&mut settings);
        self.refactor(&Refactor::Configure(settings), "Document settings changed");
    }

    /// The graph that is the body of `id`, if it is a function or a macro.
    pub(super) fn body_graph(&self, id: SymbolId) -> Option<GraphId> {
        let symbols = self.workspace.document()?.authoring().symbols();
        match symbols.function(id) {
            Some(function) => Some(function.graph),
            None => Some(symbols.expansion(id)?.graph),
        }
    }

    pub(super) fn create_symbol(&mut self, kind: NewSymbol) -> Task<Message> {
        // What is made while the code of a class is open is that class's, as in a Blueprint.
        let open = self.workspace.document().and_then(|document| {
            let symbols = document.authoring().symbols();
            symbols.context(symbols.home(self.workspace.active.graph()))
        });
        let (refactor, status) = match (kind, open) {
            (NewSymbol::Function, Some(class)) => {
                (Refactor::CreateMethod(class), "Function created")
            }
            (NewSymbol::Signal(None), Some(class)) => NewSymbol::Signal(Some(class)).refactor(),
            // A signal of no class has no instance to emit it.
            (NewSymbol::Signal(None), None) => {
                self.status =
                    "A signal belongs to a class: open the code of one, or use its + Member signal";
                return Task::none();
            }
            (kind, _) => kind.refactor(),
        };
        let Some(symbol) = self.refactor(&refactor, status) else {
            return Task::none();
        };
        let task = if self.body_graph(symbol).is_some() {
            self.shown(status)
        } else {
            Task::none()
        };
        self.inspect_symbol(symbol);
        task
    }

    pub(super) fn duplicate_symbol(&mut self, id: SymbolId) -> Task<Message> {
        let Some(document) = self.workspace.document() else {
            return Task::none();
        };
        let symbols = document.authoring().symbols();
        let refactor = if symbols.function(id).is_some() {
            Refactor::DuplicateFunction(id)
        } else if symbols.variable(id).is_some() {
            Refactor::DuplicateVariable(id)
        } else {
            Refactor::Duplicate(id)
        };
        let status = "Declaration duplicated";
        let Some(copy) = self.refactor(&refactor, status) else {
            return Task::none();
        };
        let task = if self.body_graph(copy).is_some() {
            self.shown(status)
        } else {
            Task::none()
        };
        self.inspect_symbol(copy);
        task
    }

    /// The `Delete` key where no widget took it: it is for what was picked in the Explorer,
    /// never for the nodes selected behind it.
    pub(super) fn delete_picked(&mut self) {
        if let Some(id) = self.declarations.picked() {
            self.delete_symbol(id);
        }
    }

    /// The `F2` key where no widget took it, for the same declaration.
    pub(super) fn rename_picked(&mut self) -> Task<Message> {
        match self.declarations.picked() {
            Some(_) => self.begin_rename(),
            None => Task::none(),
        }
    }

    pub(super) fn delete_symbol(&mut self, id: SymbolId) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let symbols = document.authoring().symbols();
        let refactor = if symbols.function(id).is_some() {
            Refactor::DeleteFunction(id)
        } else if symbols.variable(id).is_some() {
            Refactor::DeleteVariable(id)
        } else {
            Refactor::Delete(id)
        };
        self.refactor(&refactor, "Declaration deleted · Ctrl+Z restores it");
    }

    pub(super) fn rename_symbol(&mut self) {
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let name = self.declarations.name.clone();
        let from = self.workspace.active.document();
        let Some(graph) = self.body_graph(id) else {
            let document = self.workspace.document();
            let variable = document.is_some_and(|d| d.authoring().symbols().variable(id).is_some());
            let refactor = if variable {
                Refactor::RenameVariable { id, name }
            } else {
                Refactor::Rename { id, name }
            };
            let called = self.declarations.name.clone();
            self.rename_called((from, id), &called, |studio| {
                studio
                    .refactored(&refactor, "Declaration renamed")
                    .is_some()
            });
            return;
        };
        // A function of a class is kept under the name of its class.
        let symbols = self.workspace.document().map(|d| d.authoring().symbols());
        let class = symbols.and_then(|symbols| symbols.class(symbols.function(id)?.owner?));
        let name = match class {
            Some(class) if !name.contains('.') => [&class.name, ".", &name].concat(),
            _ => name,
        };
        let tab = self.workspace.active.with_graph(graph);
        self.rename_called((from, id), &name, |studio| {
            match studio.workspace.rename_graph(tab, &name) {
                Ok(()) => {
                    studio.status = "Declaration renamed";
                    studio.declarations.forget_buffers();
                    return true;
                }
                Err(StructureError::Graph(GraphError::NoChange)) => {}
                Err(error) => studio.refuse(error.message()),
            }
            false
        });
    }

    pub(super) fn apply_form(&mut self) {
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let Some(document) = self.workspace.document() else {
            return;
        };
        let Some(form) = self.declarations.form() else {
            return;
        };
        match form.refactor(document.authoring().symbols(), id) {
            Ok(refactor) => {
                self.refactor(&refactor, "Declaration applied");
            }
            Err(message) => self.refuse(message),
        }
    }

    /// Put a node of `kind` where the node waiting to be replaced is.
    pub(in crate::studio) fn replace_with(&mut self, node: NodeId, kind: Kind) {
        let graph = self.workspace.active.graph();
        let before = self.workspace.revision();
        let refactor = Refactor::ReplaceNode { graph, node, kind };
        self.refactor(&refactor, "Node replaced");
        if self.workspace.revision() != before {
            let nodes = self.session().graph().nodes();
            let placed = nodes.map(|node| node.id()).max();
            self.select(placed);
        }
    }

    /// The nodes a command about the selection applies to.
    fn selected_nodes(&self) -> Vec<NodeId> {
        let graph = self.session().graph();
        let nodes = graph.nodes().map(|node| node.id());
        nodes.filter(|id| self.selection.contains(id)).collect()
    }

    pub(super) fn structural(&mut self, act: Act) -> Task<Message> {
        let graph = self.workspace.active.graph();
        let declaration = self.declarations.selected();
        let node = self.selected();
        if matches!(act, Act::Replace) {
            self.declarations.replacing = node;
            self.status = match node {
                Some(_) => "Choose the node that replaces the selected one",
                None => "Select one node to replace",
            };
            return match node {
                Some(_) => self.update(Message::Shortcut(
                    crate::studio::menu::Command::SearchPalette,
                )),
                None => Task::none(),
            };
        }
        if let Act::Recast(kind) = act {
            if let Some(node) = node {
                self.replace_with(node, kind);
            }
            return Task::none();
        }
        let refactor = match act {
            Act::Visibility(visibility) => {
                declaration.map(|id| Refactor::SetVisibility { id, visibility })
            }
            Act::Owner(owner) => declaration.map(|id| Refactor::SetOwner { id, owner }),
            Act::Base(base) => declaration.map(|class| Refactor::Reparent { class, base }),
            Act::Override(target) => {
                declaration.map(|function| Refactor::SetOverride { function, target })
            }
            Act::Extract(into) => Some(Refactor::Extract {
                graph,
                nodes: self.selected_nodes(),
                into,
            }),
            Act::Expand => node.map(|node| Refactor::ExpandNode { graph, node }),
            Act::Split(endpoint, output) => Some(Refactor::Split {
                graph,
                endpoint,
                output,
            }),
            Act::Recombine => node.map(|node| Refactor::Recombine { graph, node }),
            _ => None,
        };
        let Some(refactor) = refactor else {
            self.status = "Select what the command applies to";
            return Task::none();
        };
        let extracted = matches!(refactor, Refactor::Extract { .. });
        let source = self.workspace.active;
        let created = self.refactor(&refactor, "Change applied");
        let Some(symbol) = created.filter(|_| extracted) else {
            return Task::none();
        };
        // The nodes moved into a new body; the author stays where the use is.
        self.workspace.open(source);
        let task = self.shown("Selection extracted");
        self.inspect_symbol(symbol);
        task
    }
}
