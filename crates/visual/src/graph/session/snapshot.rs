//! Detached persistable content and its validated materialization.

use super::{GraphError, ImportError, Revision, Session, unresolved, valid_title};
use crate::graph::Nominals;
use crate::graph::slots::{self, Slots};
use crate::graph::{
    CommentFrame, Contract, DataType, FrameId, FrameRect, Given, Kind, Literal, MAX_EDGES, Node,
    NodeId, Pin, Position, Properties, SymbolId, Trigger, Watched,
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
    /// What its breakpoint does, when that is more than stopping.
    pub trigger: Option<Box<Trigger>>,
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
        let trigger = self.trigger.take();
        self.trigger = trigger.and_then(|held| held.renamed(rename).boxed());
    }

    /// Replace the numbers of the nodes its breakpoint reads; one that `number`
    /// does not know is let go.
    pub(crate) fn renumber(&mut self, number: &impl Fn(usize) -> Option<usize>) {
        let held = |watched| match watched {
            Watched::Output { node, pin } => number(node).map(|node| Watched::Output { node, pin }),
            other => Some(other),
        };
        let trigger = self.trigger.take();
        self.trigger = trigger.and_then(|trigger| trigger.mapped(held).boxed());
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
            trigger: node.trigger.clone(),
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
                trigger: record.trigger.clone(),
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

pub(super) fn reserve<T>(items: &mut Vec<T>, additional: usize) -> Result<(), GraphError> {
    items
        .try_reserve_exact(additional)
        .map_err(|_| GraphError::Capacity)
}
