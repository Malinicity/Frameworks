//! Why stored content is not admitted, and the admission of its connections: each refusal says
//! which connection, between what, and why.

use super::snapshot::{EdgeRecord, reserve};
use super::{GraphError, Session};
use crate::graph::slots::{Held, Side, Slot};
use crate::graph::{EdgeId, Endpoint, NodeId, Pin};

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
    /// One stored connection that cannot be.
    Connection(Broken),
    /// Connections that lead back to where they start.
    Cycle(Ring),
}

/// Why one stored connection is not admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    MissingNode,
    OccupiedInput,
    ExecutionFanOut,
    Graph(GraphError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Broken {
    pub edge: u64,
    pub from: (usize, Pin),
    pub to: (usize, Pin),
    pub cause: Cause,
    /// The connection that already holds the pin, when it is taken.
    pub other: Option<u64>,
}

/// The most connections of a cycle that are told.
pub const RING: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ring {
    /// Connections of one cycle, in the order they lead, as many as are kept.
    pub edges: [u64; RING],
    /// How many connections the cycle has.
    pub length: usize,
}

impl ImportError {
    pub const fn message(self) -> &'static str {
        match self.reason() {
            Self::Capacity => "The graph exceeds the admitted identity capacity.",
            Self::IdentityOrder => "Identities must be unique and in ascending order.",
            Self::CounterTooLow => "An allocation counter is below a stored identity.",
            Self::MissingNode => "A connection refers to a node that is not stored.",
            Self::MissingMember => "A comment frame refers to a node that is not stored.",
            Self::OccupiedInput => "Two connections target the same input.",
            Self::ExecutionFanOut => "An execution output has more than one connection.",
            Self::EmptyDocument => "The document contains no graphs.",
            Self::TooManyGraphs => concat!(
                "The document contains more than ",
                crate::document::graph_limit!(),
                " graphs."
            ),
            Self::DuplicateGraph => "Two graphs share one identity.",
            Self::GraphName => "Graph names must be valid and different from each other.",
            Self::GraphCounter => "The graph identity counter is missing or too low.",
            Self::Declarations(error) => error.message(),
            Self::Graph(error) => error.message(),
            // `reason` gives neither.
            Self::Connection(_) | Self::Cycle(_) => "A connection is not admitted.",
        }
    }

    /// The same, without saying which connection.
    pub const fn reason(self) -> Self {
        match self {
            Self::Connection(broken) => match broken.cause {
                Cause::MissingNode => Self::MissingNode,
                Cause::OccupiedInput => Self::OccupiedInput,
                Cause::ExecutionFanOut => Self::ExecutionFanOut,
                Cause::Graph(error) => Self::Graph(error),
            },
            Self::Cycle(_) => Self::Graph(GraphError::DataCycle),
            other => other,
        }
    }
}

impl From<GraphError> for ImportError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

impl Session {
    /// Each connection takes the slot that owns it: two producers for one data
    /// input, or two destinations for one execution output, find it taken.
    pub(super) fn restore_edges(&mut self, edges: &[EdgeRecord]) -> Result<(), ImportError> {
        for edge in edges {
            self.restore_edge(edge).map_err(|(cause, other)| {
                ImportError::Connection(Broken {
                    edge: edge.id,
                    from: edge.from,
                    to: edge.to,
                    cause,
                    other,
                })
            })?;
        }
        self.reject_data_cycles()
    }

    fn restore_edge(&mut self, edge: &EdgeRecord) -> Result<(), (Cause, Option<u64>)> {
        let end = |(node, pin): (usize, Pin)| Endpoint {
            node: NodeId(node),
            pin,
        };
        let graph = |error| (Cause::Graph(error), None);
        let (from, to) = (end(edge.from), end(edge.to));
        let missing = (Cause::MissingNode, None);
        self.graph.node(from.node).ok_or(missing)?;
        self.graph.node(to.node).ok_or(missing)?;
        let stored = self.graph.stored_type(from, to).map_err(graph)?;
        let (slot, far) = Slot::of(from, to, stored);
        if let Some(taken) = self.graph.held(slot) {
            let cause = match slot.side {
                Side::Input => Cause::OccupiedInput,
                Side::Output => Cause::ExecutionFanOut,
            };
            return Err((cause, Some(taken.id.0)));
        }
        let mut held = Some(Held {
            id: EdgeId(edge.id),
            far,
        });
        self.graph.swap_slot(slot, &mut held).map_err(graph)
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
            return Ok(());
        }
        Err(match self.cycle(&pending)? {
            Some(ring) => ImportError::Cycle(ring),
            None => ImportError::Graph(GraphError::DataCycle),
        })
    }

    /// One cycle among the nodes still `pending`. Each of them takes from another of them, so
    /// going back from any one comes round.
    fn cycle(&self, pending: &[u32]) -> Result<Option<Ring>, ImportError> {
        let waits = |node: usize| pending.get(node).is_some_and(|degree| *degree > 0);
        let Some(mut at) = (0..pending.len()).find(|node| waits(*node)) else {
            return Ok(None);
        };
        // The place each node has on the way back, from one.
        let mut seen = Vec::new();
        reserve(&mut seen, pending.len())?;
        seen.resize(pending.len(), 0_usize);
        let mut way: Vec<u64> = Vec::new();
        reserve(&mut way, pending.len())?;
        loop {
            match seen.get_mut(at) {
                Some(place) if *place == 0 => *place = way.len() + 1,
                Some(place) => {
                    let mut ring = Ring {
                        edges: [0; RING],
                        length: way.len() + 1 - *place,
                    };
                    let back = way.iter().skip(*place - 1).rev();
                    for (kept, edge) in ring.edges.iter_mut().zip(back) {
                        *kept = *edge;
                    }
                    return Ok(Some(ring));
                }
                None => return Ok(None),
            }
            let Some(node) = self.graph.node(NodeId(at)) else {
                return Ok(None);
            };
            let mut from = node.slots.iter();
            let back = from.find(|(side, _, held)| *side == Side::Input && waits(held.far.node.0));
            let Some((_, _, held)) = back else {
                return Ok(None);
            };
            way.push(held.id.0);
            at = held.far.node.0;
        }
    }
}
