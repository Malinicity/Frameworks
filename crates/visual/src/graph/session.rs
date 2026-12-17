mod error;
mod frame;
mod group;
mod snapshot;

pub use error::GraphError;

pub use snapshot::{Counters, EdgeRecord, FrameRecord, GraphData, ImportError, NodeRecord};

use super::history::{Change, SlotChange};
use super::node::Incoming;
use super::{
    EdgeId, Endpoint, Graph, Kind, Node, NodeId, NodeTemplate, Position, Properties, ValueType,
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
}

impl DisconnectScope {
    pub fn contains(self, link: &super::Link) -> bool {
        match self {
            Self::Node(id) => link.from.node == id || link.to.node == id,
            Self::Output(endpoint) => link.from == endpoint,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edit {
    Add(Kind, Position),
    Move(NodeId, Position),
    Rename(NodeId, String),
    Properties(NodeId, Properties),
    Delete(NodeId),
    Duplicate(NodeId),
    Paste(NodeTemplate, Position),
    Connect(Endpoint, Endpoint),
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
    /// Reserve at the document boundary, never during pointer motion or link
    /// admission. Capacities are explicit; exhaustion is a refusal.
    pub fn new(nodes: usize, history: usize) -> Result<Self, GraphError> {
        let mut graph = Graph::default();
        let mut changes = Vec::new();
        let mut tokens = Vec::new();
        let mut visited = Vec::new();
        let mut pending = Vec::new();
        graph
            .nodes
            .try_reserve_exact(nodes)
            .map_err(|_| GraphError::Capacity)?;
        graph
            .frames
            .try_reserve_exact(nodes)
            .map_err(|_| GraphError::Capacity)?;
        changes
            .try_reserve_exact(history)
            .map_err(|_| GraphError::Capacity)?;
        tokens
            .try_reserve_exact(history)
            .map_err(|_| GraphError::Capacity)?;
        visited
            .try_reserve_exact(nodes)
            .map_err(|_| GraphError::Capacity)?;
        pending
            .try_reserve_exact(nodes)
            .map_err(|_| GraphError::Capacity)?;
        Ok(Self {
            graph,
            revision: Revision::default(),
            next_edge: 0,
            history: changes,
            tokens,
            base_token: 0,
            next_token: 0,
            cursor: 0,
            node_limit: nodes,
            history_limit: history,
            visited,
            pending,
        })
    }

    /// Advance the revision without changing content, so anything addressed to
    /// an earlier revision of this session is refused.
    pub fn renew(&mut self) -> Result<(), GraphError> {
        self.revision = self.next_revision(self.revision)?;
        Ok(())
    }

    pub const fn graph(&self) -> &Graph {
        &self.graph
    }

    pub const fn revision(&self) -> Revision {
        self.revision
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

    fn admit_edit(&self, expected: Revision) -> Result<Revision, GraphError> {
        let revision = self.next_revision(expected)?;
        if self.cursor == self.history_limit {
            return Err(GraphError::Capacity);
        }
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
        self.graph.nodes.push(None);
        self.visited.push(false);
        Ok(Change::Presence {
            node: (
                id,
                Some(Node::from_template(id, template, position, self.revision)),
            ),
            outgoing: Vec::new(),
        })
    }

    fn slots_where(
        &self,
        predicate: impl Fn(&super::Link) -> bool,
    ) -> Result<Vec<SlotChange>, GraphError> {
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(self.graph.edges().filter(&predicate).count())
            .map_err(|_| GraphError::Capacity)?;
        slots.extend(self.graph.edges().filter(predicate).map(|link| SlotChange {
            endpoint: link.to,
            alternate: None,
        }));
        Ok(slots)
    }

    fn delete(&self, id: NodeId) -> Result<Change, GraphError> {
        self.graph.node(id).ok_or(GraphError::MissingNode)?;
        let outgoing = self.slots_where(|link| link.from.node == id && link.to.node != id)?;
        Ok(Change::Presence {
            node: (id, None),
            outgoing,
        })
    }

    fn disconnect_all(
        &self,
        scope: DisconnectScope,
    ) -> Result<(Change, Option<NodeId>), GraphError> {
        let id = match scope {
            DisconnectScope::Node(id) => id,
            DisconnectScope::Output(endpoint) => {
                let node = self
                    .graph
                    .node(endpoint.node)
                    .ok_or(GraphError::MissingNode)?;
                node.kind()
                    .output_type(endpoint.pin)
                    .ok_or(GraphError::InvalidPin)?;
                endpoint.node
            }
        };
        self.graph.node(id).ok_or(GraphError::MissingNode)?;
        let slots = self.slots_where(|link| scope.contains(link))?;
        if slots.is_empty() {
            return Err(GraphError::NoChange);
        }
        Ok((Change::Disconnect(slots), Some(id)))
    }

    fn data_cycle(&mut self, from: NodeId, to: NodeId) -> Result<bool, GraphError> {
        self.visited.fill(false);
        self.pending.clear();
        let first = self
            .visited
            .get_mut(from.0)
            .ok_or(GraphError::MissingNode)?;
        *first = true;
        self.pending.push(from);
        while let Some(id) = self.pending.pop() {
            if id == to {
                return Ok(true);
            }
            let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
            for ((_, ty), incoming) in node.kind().inputs().iter().zip(node.incoming.iter()) {
                if *ty == ValueType::Execution {
                    continue;
                }
                if let Some(link) = incoming {
                    let seen = self
                        .visited
                        .get_mut(link.source.node.0)
                        .ok_or(GraphError::MissingNode)?;
                    if !*seen {
                        *seen = true;
                        // Each allocated node ID is admitted at most once.
                        self.pending.push(link.source.node);
                    }
                }
            }
        }
        Ok(false)
    }

    fn connect(&mut self, from: Endpoint, to: Endpoint) -> Result<Change, GraphError> {
        let ty = self.graph.connection_type(from, to)?;
        if self
            .graph
            .incoming(to)?
            .is_some_and(|link| link.source == from)
        {
            return Err(GraphError::NoChange);
        }
        if ty != ValueType::Execution && self.data_cycle(from.node, to.node)? {
            return Err(GraphError::DataCycle);
        }
        let displaced = if ty == ValueType::Execution {
            self.graph
                .edges()
                .find(|link| link.from == from && link.to != to)
                .map(|link| SlotChange {
                    endpoint: link.to,
                    alternate: None,
                })
        } else {
            None
        };
        let next = self.next_edge.checked_add(1).ok_or(GraphError::Exhausted)?;
        self.next_edge = next;
        Ok(Change::Links {
            primary: SlotChange {
                endpoint: to,
                alternate: Some(Incoming {
                    id: EdgeId(next),
                    source: from,
                }),
            },
            displaced,
        })
    }

    fn prepare(&mut self, edit: Edit) -> Result<(Change, Option<NodeId>), GraphError> {
        let (change, selection) = match edit {
            Edit::Add(kind, position) => {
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
                let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
                if title == node.title() {
                    return Err(GraphError::NoChange);
                }
                let alternate = Some(Box::<str>::from(title));
                (Change::Rename { id, alternate }, Some(id))
            }
            Edit::Properties(id, alternate) => {
                let node = self.graph.node(id).ok_or(GraphError::MissingNode)?;
                if node.properties() == alternate {
                    return Err(GraphError::NoChange);
                }
                (Change::Properties { id, alternate }, Some(id))
            }
            Edit::Delete(id) => (self.delete(id)?, None),
            Edit::Connect(from, to) => (self.connect(from, to)?, Some(to.node)),
            Edit::DisconnectAll(scope) => return self.disconnect_all(scope),
            Edit::Disconnect(endpoint) => {
                if self.graph.incoming(endpoint)?.is_none() {
                    return Err(GraphError::NoChange);
                }
                (
                    Change::Links {
                        primary: SlotChange {
                            endpoint,
                            alternate: None,
                        },
                        displaced: None,
                    },
                    Some(endpoint.node),
                )
            }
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
        let token = self
            .next_token
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        change.toggle(&mut self.graph, revision)?;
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
