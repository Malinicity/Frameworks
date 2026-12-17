use super::{GraphTab, Studio};
use crate::graph::node_bounds;
use iced::Rectangle;
use visual::graph::{FrameId, GraphError, Node, NodeId, Revision};

impl Studio {
    pub(super) fn selected(&self) -> Option<NodeId> {
        match self.selection.as_slice() {
            [id] => Some(*id),
            _ => None,
        }
    }

    pub(super) fn current(&mut self, tab: GraphTab, revision: Revision) -> bool {
        if tab == self.workspace.active && revision == self.session().revision() {
            true
        } else {
            self.status = GraphError::StaleRevision.message();
            false
        }
    }

    pub(super) fn select(&mut self, id: Option<NodeId>) {
        self.selected_frame = None;
        let id = id.filter(|id| self.session().graph().node(*id).is_some());
        self.selection.clear();
        self.selection.extend(id);
        self.refresh_selection();
    }

    pub(super) fn select_frame(&mut self, id: FrameId) {
        self.selection.clear();
        self.selected_frame = Some(id);
        self.refresh_selection();
    }

    pub(super) fn clear_name_error(&mut self) {
        if self.name_error.take().is_some() {
            self.status = "Ready";
        }
    }

    /// Submitting the current title is a no-op, not an invalid draft.
    pub(super) fn refuse_rename(&mut self, error: GraphError) {
        if error == GraphError::NoChange {
            self.refresh_selection();
        } else {
            self.name_error = Some(error);
        }
    }

    pub(super) fn refresh_selection(&mut self) {
        self.selected_frame = self
            .selected_frame
            .filter(|id| self.workspace.session().graph().frame(*id).is_some());
        self.selection
            .retain(|id| self.workspace.session().graph().node(*id).is_some());
        self.declarations.select(None);
        self.clear_name_error();
        self.name.clear();
        if let Some(node) = self
            .selected()
            .and_then(|id| self.workspace.session().graph().node(id))
        {
            self.name.push_str(node.title());
        } else if let Some(frame) = self
            .selected_frame
            .and_then(|id| self.workspace.session().graph().frame(id))
        {
            self.name.push_str(frame.title());
        }
    }

    pub(super) fn toggle_selection(&mut self, id: NodeId) {
        self.selected_frame = None;
        if self.session().graph().node(id).is_none() {
            return;
        }
        match self.selection.binary_search(&id) {
            Ok(index) => {
                self.selection.remove(index);
            }
            Err(index) => self.selection.insert(index, id),
        }
        self.refresh_selection();
    }

    pub(super) fn select_all(&mut self) {
        self.selected_frame = None;
        self.selection.clear();
        self.selection
            .extend(self.workspace.session().graph().nodes().map(Node::id));
        self.refresh_selection();
    }

    pub(super) fn select_area(&mut self, area: Rectangle, additive: bool) {
        self.selected_frame = None;
        if !additive {
            self.selection.clear();
        }
        let prior = self.selection.len();
        for node in self.workspace.session().graph().nodes() {
            if node_bounds(node).intersects(&area)
                && self
                    .selection
                    .get(..prior)
                    .is_some_and(|ids| ids.binary_search(&node.id()).is_err())
            {
                self.selection.push(node.id());
            }
        }
        self.selection.sort_unstable();
        self.refresh_selection();
    }
}
