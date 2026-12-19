//! Detached persistable content and its validated materialization.

use super::{GraphError, Revision, Session, unresolved, valid_title};
use crate::graph::Nominals;
use crate::graph::slots::{self, Held, Side, Slot, Slots};
use crate::graph::{
    CommentFrame, Contract, DataType, EdgeId, Endpoint, FrameId, FrameRect, Given, Kind, Literal,
    MAX_EDGES, Node, NodeId, Pin, Position, Properties, SymbolId,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Counters {
    pub nodes: usize,
    pub edges: u64,
    pub frames: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeRecord {
    pub id: usize,
    pub kind: Kind,
    pub title: Option<Box<str>>,
    pub position: Position,
    pub properties: Properties,
    /// Present exactly on literal nodes.
    pub literal: Option<Literal>,
    /// What its inputs take while nothing is connected to them.
    pub given: Given,
}

impl NodeRecord {
    /// The values written in the node.
    pub fn values(&self) -> impl Iterator<Item = &Literal> {
        let given = self.given.iter().map(|(_, value)| value);
        self.literal.iter().chain(given)
    }

    /// Replace the identities it and its values mention.
    pub(crate) fn rename(&mut self, rename: &impl Fn(SymbolId) -> SymbolId) {
        self.kind = self.kind.renamed(rename);
        self.literal = self.literal.as_ref().map(|held| held.renamed(rename));
        self.given = std::mem::take(&mut self.given).renamed(rename);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EdgeRecord {
    pub id: u64,
    pub from: (usize, Pin),
    pub to: (usize, Pin),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameRecord {
    pub id: usize,
    pub title: Box<str>,
    pub rect: FrameRect,
    pub members: Vec<usize>,
}

/// Persistable content of one graph, independent of any live session.
/// Records are in ascending identity order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GraphData {
    pub counters: Counters,
    pub nodes: Vec<NodeRecord>,
    pub edges: Vec<EdgeRecord>,
    pub frames: Vec<FrameRecord>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportError {
    Capacity,
    IdentityOrder,
    CounterTooLow,
    MissingNode,
    MissingMember,
    OccupiedInput,
    ExecutionFanOut,
    EmptyDocument,
    TooManyGraphs,
    DuplicateGraph,
    GraphName,
    GraphCounter,
    Declarations(crate::semantic::SymbolError),
    Graph(GraphError),
}

impl ImportError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Capacity => "The graph exceeds the admitted identity capacity.",
            Self::IdentityOrder => "Identities must be unique and in ascending order.",
            Self::CounterTooLow => "An allocation counter is below a stored identity.",
            Self::MissingNode => "A connection refers to a node that is not stored.",
            Self::MissingMember => "A comment frame refers to a node that is not stored.",
            Self::OccupiedInput => "Two connections target the same input.",
            Self::ExecutionFanOut => "An execution output has more than one connection.",
            Self::EmptyDocument => "The document contains no graphs.",
            Self::TooManyGraphs => "The document contains more than 64 graphs.",
            Self::DuplicateGraph => "Two graphs share one identity.",
            Self::GraphName => "Graph names must be valid and different from each other.",
            Self::GraphCounter => "The graph identity counter is missing or too low.",
            Self::Declarations(error) => error.message(),
            Self::Graph(error) => error.message(),
        }
    }
}

impl From<GraphError> for ImportError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

impl GraphData {
    /// Whether a session could be built from this data, with references to
    /// declarations resolved by `resolve`.
    pub(crate) fn admit_with(
        &self,
        resolve: impl Fn(Kind) -> Option<Arc<Contract>>,
        nominals: &Arc<Nominals>,
    ) -> Result<(), ImportError> {
        let slots = self.counters.nodes.max(self.counters.frames);
        if slots > crate::document::MAX_NODES {
            return Err(ImportError::Capacity);
        }
        Session::restore_with(self, slots, 0, resolve, nominals).map(drop)
    }

    /// Whether this content materializes as a graph. It is the admission that
    /// [`Session::restore`] performs, so nothing is written that could not be
    /// opened again. Incomplete programs are admitted.
    pub fn admit(&self) -> Result<(), ImportError> {
        self.admit_with(|_| None, &Arc::default())
    }
}

impl Session {
    /// Release the edits that can no longer be redone. A document history that
    /// takes a new branch calls this on the sessions its dropped steps named.
    pub fn discard_redo(&mut self) {
        self.history.truncate(self.cursor);
        self.tokens.truncate(self.cursor);
    }

    /// The allocation high-water marks. Undo does not lower them, and they are
    /// part of the persisted content, so identities are never assigned twice.
    pub fn counters(&self) -> Counters {
        Counters {
            nodes: self.graph.nodes.len(),
            edges: self.next_edge,
            frames: self.graph.frames.len(),
        }
    }

    /// Raise the allocation high-water marks to at least `floor`, so a session
    /// that takes the place of another never assigns its identities again.
    pub(crate) fn raise_counters(&mut self, floor: Counters) -> Result<(), GraphError> {
        if floor.nodes.max(floor.frames) > self.node_limit {
            return Err(GraphError::Capacity);
        }
        let graph = &mut self.graph;
        if floor.nodes > graph.nodes.len() {
            let room = floor.nodes - graph.nodes.len();
            let reserved = graph.nodes.try_reserve(room);
            reserved.map_err(|_| GraphError::Capacity)?;
            graph.nodes.resize_with(floor.nodes, || None);
            self.visited.resize(floor.nodes, false);
        }
        if floor.frames > graph.frames.len() {
            let room = floor.frames - graph.frames.len();
            let reserved = graph.frames.try_reserve(room);
            reserved.map_err(|_| GraphError::Capacity)?;
            graph.frames.resize_with(floor.frames, || None);
        }
        self.next_edge = self.next_edge.max(floor.edges);
        Ok(())
    }

    /// Copy the persistable content. History, revisions and members that only
    /// history can restore are not part of it.
    pub fn snapshot(&self) -> Result<GraphData, GraphError> {
        let graph = &self.graph;
        let mut data = GraphData {
            counters: self.counters(),
            ..GraphData::default()
        };
        reserve(&mut data.nodes, graph.nodes().count())?;
        reserve(&mut data.edges, graph.edges().count())?;
        reserve(&mut data.frames, graph.frames().count())?;
        data.nodes.extend(graph.nodes().map(|node| NodeRecord {
            id: node.id().number(),
            kind: node.kind(),
            title: node.title.clone(),
            position: node.position(),
            properties: node.properties(),
            literal: node.literal().cloned(),
            given: node.kept(),
        }));
        data.edges.extend(graph.edges().map(|link| EdgeRecord {
            id: link.id.number(),
            from: (link.from.node.number(), link.from.pin),
            to: (link.to.node.number(), link.to.pin),
        }));
        data.edges.sort_unstable_by_key(|edge| edge.id);
        for frame in graph.frames() {
            let mut members = Vec::new();
            reserve(&mut members, frame.members.len())?;
            members.extend(
                frame
                    .members
                    .iter()
                    .filter(|id| graph.node(**id).is_some())
                    .map(|id| id.number()),
            );
            data.frames.push(FrameRecord {
                id: frame.id().number(),
                title: frame.title.clone(),
                rect: frame.rect(),
                members,
            });
        }
        Ok(data)
    }

    /// Materialize stored content with its original identities, under the same
    /// invariants that interactive edits preserve. Nothing is published on error.
    pub fn restore(data: &GraphData, nodes: usize, history: usize) -> Result<Self, ImportError> {
        Self::restore_with(data, nodes, history, |_| None, &Arc::default())
    }

    /// As [`Session::restore`], resolving the contracts of nodes that refer to
    /// declarations. A reference that does not resolve is kept as it is stored.
    pub(crate) fn restore_with(
        data: &GraphData,
        nodes: usize,
        history: usize,
        resolve: impl Fn(Kind) -> Option<Arc<Contract>>,
        nominals: &Arc<Nominals>,
    ) -> Result<Self, ImportError> {
        let counters = data.counters;
        if counters.nodes > nodes || counters.frames > nodes || data.edges.len() > MAX_EDGES {
            return Err(ImportError::Capacity);
        }
        ascending(data.nodes.iter().map(|node| node.id))?;
        ascending(data.frames.iter().map(|frame| frame.id))?;
        ascending(data.edges.iter().map(|edge| edge.id))?;
        below(data.nodes.last().map(|node| node.id), counters.nodes)?;
        below(data.frames.last().map(|frame| frame.id), counters.frames)?;
        if data.edges.first().is_some_and(|edge| edge.id == 0)
            || data
                .edges
                .last()
                .is_some_and(|edge| edge.id > counters.edges)
        {
            return Err(ImportError::CounterTooLow);
        }
        let mut session = Self::new(nodes, history)?;
        session.graph.nominals = Arc::clone(nominals);
        session.graph.nodes.resize_with(counters.nodes, || None);
        session.visited.resize(counters.nodes, false);
        session.graph.frames.resize_with(counters.frames, || None);
        session.next_edge = counters.edges;
        for record in &data.nodes {
            if let Some(title) = &record.title {
                exact_title(title)?;
            }
            let literal = record.literal.as_ref().map(Literal::data_type);
            let expected: Option<DataType> = match record.kind {
                Kind::Literal(ty) => Some(ty),
                _ => None,
            };
            let oversized = record.values().any(|value| value.admit().is_err());
            if literal != expected || oversized {
                return Err(ImportError::Graph(GraphError::InvalidLiteral));
            }
            let slot = session
                .graph
                .nodes
                .get_mut(record.id)
                .ok_or(ImportError::CounterTooLow)?;
            *slot = Some(Node {
                id: NodeId(record.id),
                kind: record.kind,
                title: record.title.clone(),
                appearance: Revision::default(),
                position: record.position,
                properties: record.properties,
                literal: record.literal.clone().map(Box::new),
                given: record.given.clone(),
                resolved: if record.kind.is_resolved() {
                    resolve(record.kind)
                } else {
                    None
                },
                slots: Slots::reserved(slots::widest(record.kind))?,
            });
        }
        unresolved::attach(&mut session.graph, &data.edges);
        session.restore_edges(&data.edges)?;
        session.restore_frames(&data.frames)?;
        Ok(session)
    }

    /// Each connection takes the slot that owns it: two producers for one data
    /// input, or two destinations for one execution output, find it taken.
    fn restore_edges(&mut self, edges: &[EdgeRecord]) -> Result<(), ImportError> {
        for edge in edges {
            let end = |(node, pin): (usize, Pin)| Endpoint {
                node: NodeId(node),
                pin,
            };
            let (from, to) = (end(edge.from), end(edge.to));
            self.graph.node(from.node).ok_or(ImportError::MissingNode)?;
            self.graph.node(to.node).ok_or(ImportError::MissingNode)?;
            let (slot, far) = Slot::of(from, to, self.graph.stored_type(from, to)?);
            if self.graph.held(slot).is_some() {
                return Err(match slot.side {
                    Side::Input => ImportError::OccupiedInput,
                    Side::Output => ImportError::ExecutionFanOut,
                });
            }
            let mut held = Some(Held {
                id: EdgeId(edge.id),
                far,
            });
            self.graph.swap_slot(slot, &mut held)?;
        }
        self.reject_data_cycles()
    }

    /// Kahn's ordering over data connections: linear in nodes and edges.
    fn reject_data_cycles(&self) -> Result<(), ImportError> {
        let count = self.graph.nodes.len();
        let mut pending = Vec::new();
        reserve(&mut pending, count)?;
        pending.resize(count, 0_u32);
        let mut outgoing: Vec<(usize, usize)> = Vec::new();
        reserve(&mut outgoing, self.graph.edges().count())?;
        for node in self.graph.nodes() {
            for (side, _, held) in node.slots.iter() {
                if side == Side::Input {
                    outgoing.push((held.far.node.0, node.id.0));
                    let degree = pending.get_mut(node.id.0).ok_or(ImportError::MissingNode)?;
                    *degree += 1;
                }
            }
        }
        outgoing.sort_unstable();
        let mut ready = Vec::new();
        reserve(&mut ready, count)?;
        ready.extend(
            pending
                .iter()
                .enumerate()
                .filter(|(_, degree)| **degree == 0)
                .map(|(index, _)| index),
        );
        let mut settled = 0;
        while let Some(source) = ready.pop() {
            settled += 1;
            let start = outgoing.partition_point(|(from, _)| *from < source);
            for (_, target) in outgoing
                .iter()
                .skip(start)
                .take_while(|(from, _)| *from == source)
            {
                let degree = pending.get_mut(*target).ok_or(ImportError::MissingNode)?;
                *degree = degree.saturating_sub(1);
                if *degree == 0 {
                    ready.push(*target);
                }
            }
        }
        if settled == count {
            Ok(())
        } else {
            Err(ImportError::Graph(GraphError::DataCycle))
        }
    }

    fn restore_frames(&mut self, frames: &[FrameRecord]) -> Result<(), ImportError> {
        for record in frames {
            exact_title(&record.title)?;
            ascending(record.members.iter().copied())?;
            let mut members = Vec::new();
            reserve(&mut members, record.members.len())?;
            for id in &record.members {
                let id = NodeId(*id);
                self.graph.node(id).ok_or(ImportError::MissingMember)?;
                members.push(id);
            }
            let slot = self
                .graph
                .frames
                .get_mut(record.id)
                .ok_or(ImportError::CounterTooLow)?;
            *slot = Some(CommentFrame {
                id: FrameId(record.id),
                title: record.title.clone(),
                rect: record.rect,
                members,
                appearance: Revision::default(),
            });
        }
        Ok(())
    }
}

fn exact_title(title: &str) -> Result<(), ImportError> {
    if valid_title(title)? == title {
        Ok(())
    } else {
        Err(ImportError::Graph(GraphError::InvalidTitle))
    }
}

fn ascending<T: Ord + Copy>(mut ids: impl Iterator<Item = T>) -> Result<(), ImportError> {
    let Some(mut previous) = ids.next() else {
        return Ok(());
    };
    for id in ids {
        if id <= previous {
            return Err(ImportError::IdentityOrder);
        }
        previous = id;
    }
    Ok(())
}

fn below(last: Option<usize>, counter: usize) -> Result<(), ImportError> {
    if last.is_some_and(|id| id >= counter) {
        Err(ImportError::CounterTooLow)
    } else {
        Ok(())
    }
}

fn reserve<T>(items: &mut Vec<T>, additional: usize) -> Result<(), GraphError> {
    items
        .try_reserve_exact(additional)
        .map_err(|_| GraphError::Capacity)
}
