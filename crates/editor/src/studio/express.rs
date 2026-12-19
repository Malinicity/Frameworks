//! The dialog where a formula is typed, and the nodes it becomes.

use super::files::Dialog;
use super::selection::Combine;
use super::{Message, Studio};
use crate::graph::free_position;
use iced::{Size, Task};
use visual::authoring::Refactor;
use visual::graph::{NodeId, Position};

#[cfg(test)]
mod tests;

/// What a few operators take, so that they land clear of the other nodes.
const ROOM: Size = Size::new(690.0, 330.0);

impl Studio {
    pub(super) fn ask_formula(&mut self) -> Task<Message> {
        self.files.ask(Dialog::Formula {
            text: String::new(),
            error: None,
        });
        iced::widget::operation::focus(super::files::FORMULA_ID)
    }

    /// Place the nodes of the formula in the dialog and select them; one that
    /// cannot be read stays there with the reason.
    pub(super) fn express_formula(&mut self) -> Task<Message> {
        let Some(Dialog::Formula { text, .. }) = &self.files.dialog else {
            return Task::none();
        };
        let graph = self.workspace.active.graph();
        let position = free_position(self.session().graph(), Position::new(100, 50), ROOM);
        let refactor = Refactor::Express {
            graph,
            formula: text.as_str().into(),
            position,
        };
        let before: Vec<NodeId> = self
            .session()
            .graph()
            .nodes()
            .map(|node| node.id())
            .collect();
        let key = self.workspace.active.document();
        let planned = self.workspace.document().map(|held| held.plan(&refactor));
        let committed = match planned {
            Some(Ok(plan)) => self.workspace.commit(key, plan).map(drop),
            Some(Err(error)) => Err(error),
            None => return Task::none(),
        };
        if let Err(refused) = committed {
            if let Some(Dialog::Formula { error, .. }) = &mut self.files.dialog {
                *error = Some(refused.message());
            }
            return Task::none();
        }
        self.files.dialog = None;
        let nodes = self.session().graph().nodes().map(|node| node.id());
        let added: Vec<NodeId> = nodes.filter(|id| !before.contains(id)).collect();
        self.select_nodes(&added, Combine::Replace);
        self.status = "Formula added · Ctrl+Z removes its nodes";
        Task::none()
    }
}
