use super::files::Dialog;
use super::{Command, DOCK_SCROLL_ID, GraphTab, Message, RightTab, SIDE_SCROLL_ID, Studio, keys};
use crate::graph::node_bounds;
use iced::advanced::widget::operation::{focusable, focusable::count, scope};
use iced::advanced::widget::{Id, operate};
use iced::widget::{operation, scrollable::AbsoluteOffset};
use iced::{Rectangle, Task};
use visual::graph::{FrameId, Graph, GraphError, Node, NodeId, Revision, SymbolId};

/// How a set of nodes is folded into the selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Combine {
    Replace,
    Add,
    Toggle,
    Remove,
}

/// A selection derived from the one there is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    Invert,
    /// Add everything that feeds or leads to the selection.
    Upstream,
    /// Add everything the selection feeds or leads to.
    Downstream,
}

/// Carry out `command` unless something is being written in a field, where its
/// keys mean the text.
pub(super) fn outside(command: Command) -> Task<Message> {
    operate(count()).then(move |found| match found.focused {
        Some(_) => Task::none(),
        None => Task::done(Message::Shortcut(command)),
    })
}

const TOP: AbsoluteOffset = AbsoluteOffset { x: 0.0, y: 0.0 };

/// What the right panel is about. Another thing is read from its beginning.
#[derive(PartialEq)]
pub(super) struct Shown {
    panel: RightTab,
    /// The graph, the declaration or the part of the graph in the Inspector.
    graph: Option<GraphTab>,
    symbol: Option<SymbolId>,
    node: Option<NodeId>,
    frame: Option<FrameId>,
}

impl Studio {
    pub(super) fn beside(&self) -> Shown {
        let inspects = self.right == RightTab::Inspector;
        Shown {
            panel: self.right,
            graph: inspects.then_some(self.workspace.active),
            symbol: self.declarations.selected().filter(|_| inspects),
            node: self.selected().filter(|_| inspects),
            frame: self.selected_frame.filter(|_| inspects),
        }
    }

    pub(super) fn reset_side_scroll(&self) -> Task<Message> {
        operation::scroll_to(SIDE_SCROLL_ID, TOP)
    }

    pub(super) fn reset_dock_scroll(&mut self) -> Task<Message> {
        self.dock_scroll = 0;
        operation::scroll_to(DOCK_SCROLL_ID, TOP)
    }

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

    /// Put the keyboard in the name of what is selected.
    pub(super) fn begin_rename(&mut self) -> Task<Message> {
        if self.selected().is_none() && self.selected_frame.is_none() {
            return Task::none();
        }
        self.refresh_selection();
        self.inspector = true;
        self.right = RightTab::Inspector;
        operation::focus(keys::NAME_ID).chain(operation::select_all(keys::NAME_ID))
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

    /// Fold `nodes` into the selection the way `combine` says.
    pub(super) fn select_nodes(&mut self, nodes: &[NodeId], combine: Combine) {
        self.selected_frame = None;
        if combine == Combine::Replace {
            self.selection.clear();
        }
        let prior = self.selection.len();
        let graph = self.workspace.session().graph();
        for id in nodes.iter().filter(|id| graph.node(**id).is_some()) {
            // Only what was selected before this call is searched; what it
            // adds stays unsorted behind `prior` until the end.
            let held = self.selection.get(..prior);
            let held = held.is_some_and(|ids| ids.binary_search(id).is_ok());
            if !held && combine != Combine::Remove {
                self.selection.push(*id);
            }
        }
        if matches!(combine, Combine::Toggle | Combine::Remove) {
            let mut named = Vec::from(nodes);
            named.sort_unstable();
            let mut index = 0;
            self.selection.retain(|id| {
                let was = index < prior;
                index += 1;
                !was || named.binary_search(id).is_err()
            });
        }
        self.selection.sort_unstable();
        self.refresh_selection();
    }

    pub(super) fn select_all(&mut self) {
        self.selected_frame = None;
        self.selection.clear();
        self.selection
            .extend(self.workspace.session().graph().nodes().map(Node::id));
        self.refresh_selection();
    }

    pub(super) fn select_area(&mut self, area: Rectangle, combine: Combine) {
        let graph = self.workspace.session().graph();
        let inside = graph
            .nodes()
            .filter(|node| node_bounds(node).intersects(&area));
        let inside: Vec<NodeId> = inside.map(Node::id).collect();
        self.select_nodes(&inside, combine);
    }

    pub(super) fn select_linked(&mut self, reach: Reach) {
        let graph = self.workspace.session().graph();
        if reach == Reach::Invert {
            let all: Vec<NodeId> = graph.nodes().map(Node::id).collect();
            self.select_nodes(&all, Combine::Toggle);
            return;
        }
        let mut reached = linked(graph, &self.selection, reach == Reach::Upstream);
        reached.extend_from_slice(&self.selection);
        self.select_nodes(&reached, Combine::Add);
    }

    /// The nodes to show in full while only what is related is asked for:
    /// the selection, what leads to it and what it leads to, in order.
    pub(super) fn related_nodes(&self) -> Option<Vec<NodeId>> {
        if !self.travel.isolated || self.selection.is_empty() {
            return None;
        }
        let graph = self.workspace.session().graph();
        let mut related = linked(graph, &self.selection, true);
        related.extend(linked(graph, &self.selection, false));
        related.extend_from_slice(&self.selection);
        related.sort_unstable();
        related.dedup();
        Some(related)
    }
}

/// Everything wires lead to from `seeds`, following them backwards when
/// `upstream`. A node is admitted once, whatever loops there are.
fn linked(graph: &Graph, seeds: &[NodeId], upstream: bool) -> Vec<NodeId> {
    let mut reached = seeds.to_vec();
    let mut next = 0;
    while let Some(id) = reached.get(next).copied() {
        next += 1;
        for link in graph.edges() {
            let (near, far) = if upstream {
                (link.to.node, link.from.node)
            } else {
                (link.from.node, link.to.node)
            };
            if near == id && !reached.contains(&far) {
                reached.push(far);
            }
        }
    }
    reached
}

#[cfg(test)]
mod tests;

/// Step the fields and buttons of the open dialog, around its ends and never past them
/// to those behind it.
pub(super) fn within_modal(reverse: bool) -> Task<Message> {
    let modal = || Id::new(keys::MODAL_ID);
    operate(scope(modal(), count())).then(move |found| {
        let step = if reverse {
            operate(scope(modal(), focusable::focus_previous()))
        } else {
            operate(scope(modal(), focusable::focus_next()))
        };
        let end = if reverse {
            Some(0)
        } else {
            found.total.checked_sub(1)
        };
        // Past an end Iced leaves nothing focused: letting go first brings it round.
        if found.focused.is_some() && found.focused == end {
            operate(scope(modal(), focusable::unfocus())).chain(step)
        } else {
            step
        }
    })
}

/// What lies over the workspace: the open dialog, if any, and whether a menu is.
pub(super) type Layer = (Option<std::mem::Discriminant<Dialog>>, bool);

/// Lets go of the keyboard before `task` when something new opens over what
/// held it: a button keeps no ring, nor Enter, underneath.
pub(super) fn beneath(before: Layer, now: Layer, task: Task<Message>) -> Task<Message> {
    if before == now || now == (None, false) {
        return task;
    }
    operate(focusable::unfocus()).chain(task)
}

impl Studio {
    pub(super) fn layer(&self) -> Layer {
        let dialog = self.files.dialog.as_ref().map(std::mem::discriminant);
        (dialog, self.menu.is_some())
    }
}
