mod breakpoints;
mod compound;
mod error;
mod frame;
mod group;
mod import;
mod links;
mod rewrite;
mod snapshot;
mod unresolved;

pub(crate) use rewrite::{Rewrite, Staged, Wire};

pub use compound::{End, Rewire};
pub use error::GraphError;

pub use import::{Broken, Cause, ImportError, RING, Ring};
pub use snapshot::{Counters, EdgeRecord, FrameRecord, GraphData, NodeRecord};

use super::history::{Change, SlotChange};
use super::{
    Endpoint, Graph, Kind, Literal, Node, NodeId, NodeTemplate, Position, Properties, Trigger,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Revision(u64);

impl Revision {
    pub const fn number(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisconnectScope {
    Node(NodeId),
    Output(Endpoint),
    /// Every connection that arrives at one input.
    Input(Endpoint),
}

impl DisconnectScope {
    pub fn contains(self, link: &super::Link) -> bool {
        match self {
            Self::Node(id) => link.from.node == id || link.to.node == id,
            Self::Output(endpoint) => link.from == endpoint,
            Self::Input(endpoint) => link.to == endpoint,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edit {
    Add(Kind, Position),
    Move(NodeId, Position),
    Rename(NodeId, String),
    Properties(NodeId, Properties),
    Literal(NodeId, Literal),
    /// Say what an input takes while nothing is connected to it, or leave it
    /// to what its declaration or its type says.
    Give(Endpoint, Option<Literal>),
    /// What the breakpoint of a node does; a plain one stops every time.
    Trigger(NodeId, Box<Trigger>),
    /// Take the breakpoint out of every node.
    ClearBreakpoints,
    /// Turn every breakpoint on, or off without taking it out.
    SwitchBreakpoints(bool),
    Delete(NodeId),
    Duplicate(NodeId),
    Paste(NodeTemplate, Position),
    Connect(Endpoint, Endpoint),
    /// Remove the connection from the first endpoint to the second.
    Unlink(Endpoint, Endpoint),
    /// Remove what arrives at an input, when that is a single connection.
    Disconnect(Endpoint),
    DisconnectAll(DisconnectScope),
}

#[derive(Debug)]
pub struct Session {
    graph: Graph,
    revision: Revision,
    next_edge: u64,
    history: Vec<Change>,
    /// Identity of the content that each history entry produces.
    tokens: Vec<u64>,
    base_token: u64,
    next_token: u64,
    cursor: usize,
    node_limit: usize,
    history_limit: usize,
    visited: Vec<bool>,
    pending: Vec<NodeId>,
}

impl Session {
    /// The history is reserved here, so that recording an edit never
    /// allocates. Nodes and frames take room as they are added, never during
    /// pointer motion or link admission, and are refused past `nodes` of them.
    pub fn new(nodes: usize, history: usize) -> Result<Self, GraphError> {
        let mut changes = Vec::new();
        let mut tokens = Vec::new();
        changes
            .try_reserve_exact(history)
            .map_err(|_| GraphError::Capacity)?;
        tokens
            .try_reserve_exact(history)
            .map_err(|_| GraphError::Capacity)?;
        Ok(Self {
            graph: Graph::default(),
            revision: Revision::default(),
            next_edge: 0,
            history: changes,
            tokens,
            base_token: 0,
            next_token: 0,
            cursor: 0,
            node_limit: nodes,
            history_limit: history,
            visited: Vec::new(),
            pending: Vec::new(),
        })
    }

    /// Room for `total` node slots and for a walk over all of them, so that
    /// admitting a link does not allocate.
    fn room_for_nodes(&mut self, total: usize) -> Result<(), GraphError> {
        let nodes = total.saturating_sub(self.graph.nodes.len());
        let visited = total.saturating_sub(self.visited.len());
        let pending = total.saturating_sub(self.pending.len());
        self.graph
            .nodes
            .try_reserve(nodes)
            .and_then(|()| self.visited.try_reserve(visited))
            .and_then(|()| self.pending.try_reserve(pending))
            .map_err(|_| GraphError::Capacity)
    }

    /// Room for `total` frame slots.
    fn room_for_frames(&mut self, total: usize) -> Result<(), GraphError> {
        let more = total.saturating_sub(self.graph.frames.len());
        let reserved = self.graph.frames.try_reserve(more);
        reserved.map_err(|_| GraphError::Capacity)
    }

    /// Advance the revision without changing content, so anything addressed to
    /// an earlier revision of this session is refused.
    pub fn renew(&mut self) -> Result<(), GraphError> {
        self.revision = self.next_revision(self.revision)?;
        Ok(())
    }

    /// As [`Session::renew`], to a revision later than `other` as well, with
    /// every node presented anew. For a session that takes the place of another
    /// under the same graph identity.
    pub(crate) fn renew_past(&mut self, other: Revision) -> Result<(), GraphError> {
        let newest = self.revision.0.max(other.0);
        let next = Revision(newest.checked_add(1).ok_or(GraphError::Exhausted)?);
        self.revision = next;
        for node in self.graph.nodes.iter_mut().flatten() {
            node.appearance = next;
        }
        Ok(())
    }

    pub const fn graph(&self) -> &Graph {
        &self.graph
    }

    pub const fn revision(&self) -> Revision {
        self.revision
    }

    /// Whether this session can take `steps` more revisions and, if a
    /// direction is given, move one entry of its history that way. Changes
    /// nothing, so a document can ask every graph a step touches first.
    pub(crate) fn admits_travel(
        &self,
        steps: u64,
        backwards: Option<bool>,
    ) -> Result<(), GraphError> {
        self.revision
            .0
            .checked_add(steps)
            .ok_or(GraphError::Exhausted)?;
        match backwards {
            Some(true) if !self.can_undo() => Err(GraphError::NoChange),
            Some(false) if !self.can_redo() => Err(GraphError::NoChange),
            _ => Ok(()),
        }
    }

    #[cfg(test)]
    pub(crate) fn exhaust_revisions(&mut self) {
        self.revision = Revision(u64::MAX);
    }

    /// Whether the next recorded operation would not fit in the history.
    pub(crate) const fn history_is_full(&self) -> bool {
        self.cursor == self.history_limit
    }

    pub const fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.history.len()
    }

    /// Token of the current content. Equal tokens imply equal persistable
    /// content; undo and redo return to the tokens they had before.
    pub fn content(&self) -> u64 {
        match self
            .cursor
            .checked_sub(1)
            .and_then(|index| self.tokens.get(index))
        {
            Some(token) => *token,
            None => self.base_token,
        }
    }

    pub fn clear_history(&mut self) {
        self.base_token = self.content();
        self.tokens.clear();
        self.history.clear();
        self.cursor = 0;
    }

    fn next_revision(&self, expected: Revision) -> Result<Revision, GraphError> {
        if expected != self.revision {
            return Err(GraphError::StaleRevision);
        }
        self.revision
            .0
            .checked_add(1)
            .map(Revision)
            .ok_or(GraphError::Exhausted)
    }

    /// A node whose record this version can write anew.
    fn known(&self, id: NodeId) -> Result<&Node, GraphError> {
        let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
        match node.kind() {
            Kind::Unknown(_) => Err(GraphError::Unresolved),
            _ => Ok(node),
        }
    }

    fn admit_edit(&self, expected: Revision) -> Result<Revision, GraphError> {
        let revision = self.next_revision(expected)?;
        if self.cursor == self.history_limit {
            return Err(GraphError::Capacity);
        }
        // Checked here so that recording an admitted edit cannot run out.
        self.next_token
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        Ok(revision)
    }

    fn new_node(
        &mut self,
        template: NodeTemplate,
        position: Position,
    ) -> Result<Change, GraphError> {
        if self.graph.nodes.len() == self.node_limit {
            return Err(GraphError::Capacity);
        }
        let id = NodeId(self.graph.nodes.len());
        let node = Node::from_template(id, template, position, self.revision)?;
        self.room_for_nodes(id.0 + 1)?;
        self.graph.nodes.push(None);
        self.visited.push(false);
        Ok(Change::Presence {
            node: Box::new((id, Some(node))),
            outgoing: Vec::new(),
        })
    }

    fn delete(&self, id: NodeId) -> Result<Change, GraphError> {
        self.graph.node(id).ok_or(GraphError::MissingNode)?;
        let outgoing = self.slots_where(|slot, link| {
            slot.node != id && (link.from.node == id || link.to.node == id)
        })?;
        Ok(Change::Presence {
            node: Box::new((id, None)),
            outgoing,
        })
    }

    fn prepare(&mut self, edit: Edit) -> Result<(Change, Option<NodeId>), GraphError> {
        let (change, selection) = match edit {
            Edit::Add(kind, position) => {
                // Only the document can resolve a reference to a declaration.
                if kind.is_resolved() {
                    return Err(GraphError::Unresolved);
                }
                let id = NodeId(self.graph.nodes.len());
                (
                    self.new_node(NodeTemplate::new(kind, position), position)?,
                    Some(id),
                )
            }
            Edit::Duplicate(id) => {
                let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
                let template = node.template();
                let position = Position::new(
                    template.position().x().saturating_add(35),
                    template.position().y().saturating_add(35),
                );
                let id = NodeId(self.graph.nodes.len());
                (self.new_node(template, position)?, Some(id))
            }
            Edit::Paste(template, position) => {
                let id = NodeId(self.graph.nodes.len());
                (self.new_node(template, position)?, Some(id))
            }
            Edit::Move(id, alternate) => {
                let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
                if node.position() == alternate {
                    return Err(GraphError::NoChange);
                }
                (Change::Move((id, alternate)), Some(id))
            }
            Edit::Rename(id, title) => {
                let title = valid_title(&title)?;
                let node = self.known(id)?;
                if title == node.title() {
                    return Err(GraphError::NoChange);
                }
                let alternate = Some(Box::<str>::from(title));
                (Change::Rename { id, alternate }, Some(id))
            }
            Edit::Properties(id, alternate) => (self.set_properties(id, alternate)?, Some(id)),
            Edit::Trigger(id, trigger) => (self.set_trigger(id, &trigger)?, Some(id)),
            Edit::ClearBreakpoints => (self.clear_breakpoints()?, None),
            Edit::SwitchBreakpoints(on) => (self.switch_breakpoints(on)?, None),
            Edit::Literal(id, value) => {
                let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
                let held = node.literal().ok_or(GraphError::InvalidLiteral)?;
                if held.data_type() != value.data_type() || value.admit().is_err() {
                    return Err(GraphError::InvalidLiteral);
                }
                if *held == value {
                    return Err(GraphError::NoChange);
                }
                let alternate = Some(Box::new(value));
                (Change::Literal { id, alternate }, Some(id))
            }
            Edit::Give(input, value) => (self.give(input, value)?, Some(input.node)),
            Edit::Delete(id) => (self.delete(id)?, None),
            Edit::Connect(from, to) => (self.connect(from, to)?, Some(to.node)),
            Edit::DisconnectAll(scope) => return self.disconnect_all(scope),
            Edit::Unlink(from, to) => (self.unlink(from, to)?, Some(to.node)),
            Edit::Disconnect(endpoint) => (self.disconnect(endpoint)?, Some(endpoint.node)),
        };
        Ok((change, selection))
    }

    pub fn apply(&mut self, expected: Revision, edit: Edit) -> Result<Option<NodeId>, GraphError> {
        let revision = self.admit_edit(expected)?;
        let (change, selection) = self.prepare(edit)?;
        self.record(change, revision)?;
        Ok(selection)
    }

    fn record(&mut self, mut change: Change, revision: Revision) -> Result<(), GraphError> {
        change.toggle(&mut self.graph, revision)?;
        self.push(change, revision)
    }

    /// Make a change that is already applied the newest history entry.
    fn push(&mut self, change: Change, revision: Revision) -> Result<(), GraphError> {
        let token = self
            .next_token
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        self.history.truncate(self.cursor);
        self.history.push(change);
        self.tokens.truncate(self.cursor);
        self.tokens.push(token);
        self.next_token = token;
        self.cursor += 1;
        self.revision = revision;
        Ok(())
    }

    pub fn undo(&mut self, expected: Revision) -> Result<(), GraphError> {
        let revision = self.next_revision(expected)?;
        let cursor = self.cursor.checked_sub(1).ok_or(GraphError::NoChange)?;
        let change = self.history.get_mut(cursor).ok_or(GraphError::NoChange)?;
        change.toggle(&mut self.graph, revision)?;
        self.cursor = cursor;
        self.revision = revision;
        Ok(())
    }

    pub fn redo(&mut self, expected: Revision) -> Result<(), GraphError> {
        let revision = self.next_revision(expected)?;
        let change = self
            .history
            .get_mut(self.cursor)
            .ok_or(GraphError::NoChange)?;
        change.toggle(&mut self.graph, revision)?;
        self.cursor += 1;
        self.revision = revision;
        Ok(())
    }
}

fn valid_title(title: &str) -> Result<&str, GraphError> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 80 {
        Err(GraphError::InvalidTitle)
    } else {
        Ok(title)
    }
}
