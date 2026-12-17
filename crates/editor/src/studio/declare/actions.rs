//! Creating, naming, copying and deleting declarations of every kind, and the
//! changes that start from a selection of nodes.

use super::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use iced::Task;
use visual::authoring::{Refactor, StructureError};
use visual::document::{DocumentId, GraphId};
use visual::graph::{DataType, GraphError, Kind, NodeId, SymbolId};
use visual::semantic::Scope;

impl NewSymbol {
    fn refactor(self) -> (Refactor, &'static str) {
        let variable = |scope| Refactor::CreateVariable {
            scope,
            ty: DataType::Integer,
        };
        match self {
            Self::Member => (variable(Scope::Member), "Variable created"),
            Self::Local(owner) => (variable(Scope::Local(owner)), "Local variable created"),
            Self::ClassMember(owner) => (variable(Scope::Class(owner)), "Member created"),
            Self::Function => (Refactor::CreateFunction, "Function created"),
            Self::Structure => (Refactor::CreateStructure, "Structure created"),
            Self::Enumeration => (Refactor::CreateEnumeration, "Enumeration created"),
            Self::Class => (Refactor::CreateClass, "Class created"),
            Self::Signal(owner) => (Refactor::CreateSignal { owner }, "Signal created"),
            Self::Macro => (Refactor::CreateMacro, "Macro created"),
        }
    }
}

impl Studio {
    /// Classes of the other open documents that this one does not refer to
    /// yet, each with a label naming the class and its document.
    pub(in crate::studio) fn importable(&self) -> Vec<(String, DocumentId, SymbolId)> {
        let Some(document) = self.workspace.document() else {
            return Vec::new();
        };
        let imports = &document.authoring().symbols().imports;
        let mut offered = Vec::new();
        let others = self.workspace.documents().iter();
        for other in others.filter(|other| other.id() != document.id()) {
            for class in &other.authoring().symbols().classes {
                let mut known = imports.iter();
                if known.any(|item| item.document == other.id() && item.symbol == class.id) {
                    continue;
                }
                let mut label = String::from("+  Import ");
                label.push_str(&class.name);
                label.push_str("  · ");
                label.push_str(other.name());
                offered.push((label, other.id(), class.id));
            }
        }
        offered
    }

    pub(super) fn import_class(&mut self, document: DocumentId, class: SymbolId) {
        let mut open = self.workspace.documents().iter();
        let source = open.find(|open| open.id() == document);
        let found = source.and_then(|source| source.authoring().symbols().class(class));
        let Some(name) = found.map(|found| String::from(&*found.name)) else {
            return self.refuse("That class is no longer declared in an open document");
        };
        let refactor = Refactor::Import {
            document,
            symbol: class,
            name,
        };
        if let Some(id) = self.refactor(&refactor, "Class imported") {
            self.inspect_symbol(id);
        }
    }

    pub(super) fn take_members(&mut self, id: SymbolId) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let authoring = document.authoring();
        let interface = authoring.interface_of(id, |wanted| {
            let mut open = self.workspace.documents().iter();
            Some(open.find(|other| other.id() == wanted)?.authoring())
        });
        let Some(interface) = interface else {
            return self
                .refuse("Open the document this class comes from and the ones it inherits from");
        };
        let import = authoring.symbols().import(id);
        if import.is_some_and(|import| interface.matches(import)) {
            self.status = "The members of this class are up to date";
            return;
        }
        let refactor = Refactor::UpdateImport { id, interface };
        self.refactor(&refactor, "Members taken from the class");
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
        let (refactor, status) = kind.refactor();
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
        let Some(graph) = self.body_graph(id) else {
            let document = self.workspace.document();
            let variable = document.is_some_and(|d| d.authoring().symbols().variable(id).is_some());
            let refactor = if variable {
                Refactor::RenameVariable { id, name }
            } else {
                Refactor::Rename { id, name }
            };
            self.refactor(&refactor, "Declaration renamed");
            return;
        };
        let tab = self.workspace.active.with_graph(graph);
        match self.workspace.rename_graph(tab, &name) {
            Ok(()) => {
                self.status = "Declaration renamed";
                self.declarations.forget_buffers();
            }
            Err(StructureError::Graph(GraphError::NoChange)) => {}
            Err(error) => self.refuse(error.message()),
        }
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
        self.refactor(
            &Refactor::ReplaceNode { graph, node, kind },
            "Node replaced",
        );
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
