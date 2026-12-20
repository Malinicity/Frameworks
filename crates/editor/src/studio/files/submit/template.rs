//! Templates (canon UX-C12). A template is an ordinary document with one graph,
//! so it opens, edits and validates like any other, and nothing is read from it
//! that a document could not say.

use crate::storage::{self, Disk, Expect, StoreError};
use crate::studio::Studio;
use crate::studio::files::Dialog;
use iced::Task;
use std::path::Path;
use visual::authoring::{Authoring, HISTORY_RESERVE, NODE_RESERVE};
use visual::document::DocumentData;
use visual::graph::{Node, NodeId, Position, Session};

const GRAPH: &str = "Template";
/// A template speaks only of what every document understands.
const FOREIGN: &str = "A template holds only what the language and the engine declare";

impl Studio {
    /// The text of a template of what is selected.
    fn template_text(&self) -> Result<String, &'static str> {
        let copied = self.workspace.copy(&self.selection);
        let copied = copied.map_err(|error| error.message())?;
        let session = Session::new(NODE_RESERVE, HISTORY_RESERVE);
        let session = session.map_err(|error| error.message())?;
        let mut held = Authoring::new(storage::new_identity(), [(GRAPH.into(), session)])
            .map_err(|error| error.message())?;
        let graph = held.graphs().next().map(|(id, ..)| id).ok_or(FOREIGN)?;
        held.paste_copied(graph, &copied, Position::new(0, 0))
            .map_err(|_| FOREIGN)?;
        let data = held.snapshot().map_err(|error| error.message())?;
        let text = visual::document::encode(&data);
        text.map_err(|error| StoreError::Format(error).message())
    }

    /// Keep what is selected as `path`, which must not be taken yet.
    pub(super) fn save_template(&mut self, path: &Path) -> Task<crate::studio::Message> {
        let written = self.template_text().and_then(|text| {
            let written = storage::publish(&Disk, path, text.as_bytes(), Expect::Absent);
            written.map_err(|failed| failed.error.message())
        });
        match written {
            Ok(_) => {
                self.files.dialog = None;
                self.status = "Template saved";
            }
            Err(why) => self.refuse_template(why),
        }
        Task::none()
    }

    /// Say why, where the person is looking.
    fn refuse_template(&mut self, why: &'static str) {
        self.status = why;
        if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
            browser.fail(why, None);
        }
    }

    /// Put the nodes of a template that was read into the graph in front, as
    /// one step. Nothing changes when something it needs is not here.
    pub(super) fn insert_template(&mut self, data: &DocumentData) {
        let copied = Authoring::restore(data)
            .map_err(|_| FOREIGN)
            .and_then(|held| {
                let (graph, ..) = held.graphs().next().ok_or(FOREIGN)?;
                let nodes = held.session(graph).map(|session| session.graph().nodes());
                let ids: Vec<NodeId> = nodes.into_iter().flatten().map(Node::id).collect();
                held.copy(graph, &ids).map_err(|error| error.message())
            });
        let position = match self.add_position.take() {
            Some(position) => position,
            None => self.next_position(visual::graph::Kind::Branch),
        };
        let placed = copied.and_then(|copied| {
            let placed = self.workspace.paste(&copied, position);
            placed.map_err(|error| error.message())
        });
        match placed {
            Ok(ids) => {
                self.files.dialog = None;
                self.selected_frame = None;
                self.selection = ids;
                self.refresh_selection();
                self.status = "Template inserted";
            }
            Err(why) => self.refuse_template(why),
        }
    }
}
