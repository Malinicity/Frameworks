use super::{EdgeId, NodeId, WirePaint};
use crate::graph::geometry::size;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use visual::graph::{Graph, GraphError, Kind, Node};

// Stacks arise when copied subgraphs land on the same coordinates. A node is
// left out only when an opaque node above it has the same silhouette (origin,
// width and kind, hence the same body and pins), so every opaque pixel it
// would paint is overdrawn. Its shadow is accumulated on the node that stays.
// Painter order is restored after grouping and identities are untouched.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Entry {
    x: i32,
    y: i32,
    width: u32,
    kind: Option<usize>,
    id: Reverse<NodeId>,
}

#[derive(Default)]
pub(super) struct DrawOrder {
    nodes: Vec<Entry>,
    stacked: Vec<(NodeId, NodeId)>,
    wires: Vec<([u32; 4], Reverse<EdgeId>)>,
}

impl DrawOrder {
    pub(super) fn rebuild(
        &mut self,
        graph: &Graph,
        wires: &BTreeMap<EdgeId, WirePaint>,
    ) -> Result<(), GraphError> {
        self.nodes.clear();
        self.stacked.clear();
        self.wires.clear();
        let count = graph.nodes().count();
        self.stacked
            .try_reserve(count)
            .map_err(|_| GraphError::Capacity)?;
        self.nodes
            .try_reserve(count)
            .map_err(|_| GraphError::Capacity)?;
        self.wires
            .try_reserve(wires.len())
            .map_err(|_| GraphError::Capacity)?;
        for node in graph.nodes() {
            self.nodes.push(Entry {
                x: node.position().x(),
                y: node.position().y(),
                width: size(node).width.to_bits(),
                kind: Kind::ALL.iter().position(|kind| *kind == node.kind()),
                id: Reverse(node.id()),
            });
        }
        self.nodes.sort_unstable();
        let stacked = &mut self.stacked;
        self.nodes.dedup_by(|lower, upper| {
            let silhouette = |entry: &Entry| (entry.x, entry.y, entry.width, entry.kind);
            if silhouette(lower) != silhouette(upper) {
                return false;
            }
            let (id, top) = (lower.id.0, upper.id.0);
            let hidden = graph
                .node(id)
                .zip(graph.node(top))
                .is_some_and(|(low, high)| {
                    high.properties().enabled
                        && (!low.properties().breakpoint || high.properties().breakpoint)
                });
            if hidden {
                stacked.push((top, id));
            }
            hidden
        });
        self.stacked.sort_unstable();
        self.nodes.sort_unstable_by_key(|entry| entry.id.0);
        for (&id, wire) in wires {
            let shape = wire.shape;
            self.wires.push((
                [
                    shape.from.x.to_bits(),
                    shape.from.y.to_bits(),
                    shape.to.x.to_bits(),
                    shape.to.y.to_bits(),
                ],
                Reverse(id),
            ));
        }
        self.wires.sort_unstable();
        self.wires
            .dedup_by(|(points, Reverse(id)), (other, Reverse(top))| {
                points == other
                    && wires
                        .get(id)
                        .zip(wires.get(top))
                        .is_some_and(|(a, b)| a.shape == b.shape)
            });
        self.wires.sort_unstable_by_key(|entry| entry.1.0);
        Ok(())
    }

    /// The outline represents a coincident projection containing a selection;
    /// the actual selected identities and editing targets remain in the model.
    pub(super) fn is_selected(&self, id: NodeId, selection: &[NodeId]) -> bool {
        if selection.binary_search(&id).is_ok() {
            return true;
        }
        if selection.is_empty() {
            return false;
        }
        let start = self.stacked.partition_point(|(top, _)| *top < id);
        self.stacked[start..]
            .iter()
            .take_while(|(top, _)| *top == id)
            .any(|(_, member)| selection.binary_search(member).is_ok())
    }

    pub(super) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// The drawn node of every projection that was left out.
    pub(super) fn covering(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.stacked.iter().map(|(top, _)| *top)
    }

    pub(super) fn nodes<'a>(&'a self, graph: &'a Graph) -> impl Iterator<Item = &'a Node> {
        self.nodes.iter().filter_map(|entry| graph.node(entry.id.0))
    }
    pub(super) fn wires<'a>(
        &'a self,
        wires: &'a BTreeMap<EdgeId, WirePaint>,
    ) -> impl Iterator<Item = &'a WirePaint> {
        self.wires.iter().filter_map(|entry| wires.get(&entry.1.0))
    }
}
