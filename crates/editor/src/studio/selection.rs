use super::{GraphTab, Studio};
use crate::graph::node_bounds;
use iced::Rectangle;
use visual::graph::{GraphError, Node, NodeId, Revision};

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
        let id = id.filter(|id| self.session().graph().node(*id).is_some());
        self.selection.clear();
        self.selection.extend(id);
        self.refresh_selection();
    }

    pub(super) fn refresh_selection(&mut self) {
        self.selection.retain(|id| self.workspace.session().graph().node(*id).is_some());
        self.symbol = None;
        self.name.clear();
        if let Some(node) = self.selected().and_then(|id| self.workspace.session().graph().node(id)) {
            self.name.push_str(node.title());
        }
    }

    pub(super) fn toggle_selection(&mut self, id: NodeId) {
        if self.session().graph().node(id).is_none() {
            return;
        }
        match self.selection.binary_search(&id) {
            Ok(index) => { self.selection.remove(index); }
            Err(index) => self.selection.insert(index, id),
        }
        self.refresh_selection();
    }

    pub(super) fn select_all(&mut self) {
        self.selection.clear();
        self.selection.extend(self.workspace.session().graph().nodes().map(Node::id));
        self.refresh_selection();
    }

    pub(super) fn select_area(&mut self, area: Rectangle, additive: bool) {
        if !additive {
            self.selection.clear();
        }
        let prior = self.selection.len();
        for node in self.workspace.session().graph().nodes() {
            if node_bounds(node).intersects(&area)
                && self.selection.get(..prior).is_some_and(|ids| ids.binary_search(&node.id()).is_err())
            {
                self.selection.push(node.id());
            }
        }
        self.selection.sort_unstable();
        self.refresh_selection();
    }
}
