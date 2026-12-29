//! Creating, renaming, duplicating and deleting graphs of an open document.

use super::{Action, Dialog};
use crate::studio::navigate::Which;
use crate::studio::workspace::{GraphTab, StructureError};
use crate::studio::{Message, Studio};
use iced::Task;
use iced::widget::operation;
use visual::graph::Position;

/// A structural command. `None` addresses the graph in front.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphCommand {
    New,
    Rename(Option<GraphTab>),
    Duplicate(Option<GraphTab>),
    Delete(Option<GraphTab>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameTarget {
    New {
        document: u64,
    },
    Rename(GraphTab),
    /// A bookmark on a node, or at a place, of this graph.
    Mark(GraphTab, Option<usize>, Position),
    Renamed(Which),
}

/// The name being typed for a graph or a bookmark.
#[derive(Clone, Debug)]
pub struct NameForm {
    target: NameTarget,
    name: String,
    error: Option<&'static str>,
}

impl NameForm {
    pub const fn target(&self) -> NameTarget {
        self.target
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn error(&self) -> Option<&'static str> {
        self.error
    }
}

pub const FIELD_ID: &str = "frameworks-graph-name";

impl Studio {
    pub(super) fn graph_command(&mut self, command: GraphCommand) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        self.graph_menu = None;
        let active = self.workspace.active;
        match command {
            GraphCommand::New => {
                let document = active.document();
                let Some(open) = self.workspace.get(document) else {
                    return Task::none();
                };
                let name = open.free_name("New Graph");
                self.ask_name(NameTarget::New { document }, name)
            }
            GraphCommand::Rename(tab) => {
                let tab = match tab {
                    Some(tab) => tab,
                    None => active,
                };
                let name = self.workspace.label(tab);
                if name.is_empty() {
                    self.status = "That graph is no longer open";
                    return Task::none();
                }
                let name = name.to_owned();
                self.ask_name(NameTarget::Rename(tab), name)
            }
            GraphCommand::Duplicate(tab) => {
                let tab = match tab {
                    Some(tab) => tab,
                    None => active,
                };
                match self.workspace.duplicate_graph(tab) {
                    Ok(()) => self.shown("Graph duplicated"),
                    Err(error) => {
                        self.status = error.message();
                        Task::none()
                    }
                }
            }
            GraphCommand::Delete(tab) => self.request_deletion(match tab {
                Some(tab) => tab,
                None => active,
            }),
        }
    }

    pub(in crate::studio) fn ask_name(
        &mut self,
        target: NameTarget,
        name: String,
    ) -> Task<Message> {
        self.files.dialog = Some(Dialog::GraphName(NameForm {
            target,
            name,
            error: None,
        }));
        operation::focus(FIELD_ID).chain(operation::select_all(FIELD_ID))
    }

    pub(super) fn type_graph_name(&mut self, value: String) {
        if let Some(Dialog::GraphName(form)) = &mut self.files.dialog {
            form.name = value;
            form.error = None;
        }
    }

    pub(super) fn submit_graph_name(&mut self) -> Task<Message> {
        let Some(Dialog::GraphName(form)) = &self.files.dialog else {
            return Task::none();
        };
        let (target, name) = (form.target, form.name.clone());
        let result = match target {
            NameTarget::New { document } => self.workspace.create_graph(document, &name),
            NameTarget::Rename(tab) => match self.rename_tab(tab, &name) {
                Some(result) => result,
                // Refused for what other documents say of it; the status says why.
                None => return Task::none(),
            },
            NameTarget::Mark(tab, node, at) => self.put_mark((tab, node, at), name.trim()),
            NameTarget::Renamed(which) => self.rename_mark(which, name.trim()),
        };
        match result {
            Ok(()) => {
                self.files.dialog = None;
                self.status = match target {
                    NameTarget::New { .. } => return self.shown("Graph created"),
                    NameTarget::Rename(_) => "Graph renamed",
                    NameTarget::Mark(..) => "Bookmark added · see View > Bookmarks",
                    NameTarget::Renamed(_) => "Bookmark renamed",
                };
            }
            Err(StructureError::Graph(visual::graph::GraphError::NoChange)) => {
                self.files.dialog = None;
            }
            Err(error) => {
                if let Some(Dialog::GraphName(form)) = &mut self.files.dialog {
                    form.error = Some(error.message());
                }
            }
        }
        Task::none()
    }

    /// Rename the graph of `tab`; the cells that call its function by name follow in
    /// every document of the project. None when the rename was not tried.
    fn rename_tab(&mut self, tab: GraphTab, name: &str) -> Option<Result<(), StructureError>> {
        let document = self.workspace.get(tab.document());
        let symbols = document.map(|held| held.authoring().symbols());
        let function = symbols.and_then(|symbols| Some(symbols.function_of(tab.graph())?.id));
        let Some(id) = function else {
            return Some(self.workspace.rename_graph(tab, name));
        };
        let mut result = None;
        self.rename_called((tab.document(), id), name, |studio| {
            let done = studio.workspace.rename_graph(tab, name);
            let renamed = done.is_ok();
            result = Some(done);
            renamed
        });
        result
    }

    /// An empty graph goes at once; one with content asks first. Both undo.
    fn request_deletion(&mut self, tab: GraphTab) -> Task<Message> {
        let Some(document) = self.workspace.get(tab.document()) else {
            return Task::none();
        };
        let owner = document.authoring().symbols().function_of(tab.graph());
        if let Some(id) = owner.map(|function| function.id) {
            // A body leaves with its function and every call to it.
            let refactor = visual::authoring::Refactor::DeleteFunction(id);
            if self.kept_by_uses(tab.document(), &refactor) {
                return iced::widget::operation::focus(super::NO_FIELD_ID);
            }
            let Some(document) = self.workspace.get(tab.document()) else {
                return Task::none();
            };
            match document.plan(&refactor) {
                Ok(plan) => self.files.ask(Dialog::Impact {
                    key: tab.document(),
                    plan: Box::new(plan),
                }),
                Err(error) => self.status = error.message(),
            }
            return iced::widget::operation::focus(super::NO_FIELD_ID);
        }
        if document.graphs().nth(1).is_none() {
            self.status = StructureError::LastGraph.message();
            return Task::none();
        }
        if document.graph_is_empty(tab) {
            return self.delete_graph(tab);
        }
        self.files.dialog = Some(Dialog::DeleteGraph { tab });
        Task::none()
    }

    pub(super) fn delete_graph(&mut self, tab: GraphTab) -> Task<Message> {
        let front = self.workspace.active == tab;
        match self.workspace.delete_graph(tab) {
            Ok(()) if front => self.shown("Graph deleted · Ctrl+Z restores it"),
            Ok(()) => {
                self.status = "Graph deleted · Ctrl+Z restores it";
                Task::none()
            }
            Err(error) => {
                self.status = error.message();
                Task::none()
            }
        }
    }

    /// Text typed into the form of the open dialog.
    pub(super) fn type_name(&mut self, action: Action) -> Task<Message> {
        match (&self.files.dialog, action) {
            (Some(Dialog::GraphName(_)), Action::Name(value)) => {
                self.type_graph_name(value);
                Task::none()
            }
            (_, action) => self.browse_action(action),
        }
    }
}
