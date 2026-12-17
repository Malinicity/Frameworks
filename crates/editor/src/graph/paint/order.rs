use super::{EdgeId, NodeId, NodePaint, WirePaint};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use visual::graph::{Graph, GraphError, Node};

// Exact stacks arise when copied subgraphs land on the same coordinates.
// Only collapse equal opaque projections. Restore original painter order
// after grouping, retaining the last (topmost) identity for hit consistency.
#[derive(Default)]
pub(super) struct DrawOrder {
    nodes: Vec<(i32, i32, Reverse<NodeId>, u8)>,
    stacked: Vec<(NodeId, NodeId)>,
    wires: Vec<([u32; 4], Reverse<EdgeId>)>,
}

impl DrawOrder {
    pub(super) fn rebuild(
        &mut self,
        graph: &Graph,
        nodes: &BTreeMap<NodeId, NodePaint>,
        wires: &BTreeMap<EdgeId, WirePaint>,
    ) -> Result<(), GraphError> {
        self.nodes.clear();
        self.stacked.clear();
        self.wires.clear();
        self.stacked
            .try_reserve(nodes.len())
            .map_err(|_| GraphError::Capacity)?;
        self.nodes
            .try_reserve(nodes.len())
            .map_err(|_| GraphError::Capacity)?;
        self.wires
            .try_reserve(wires.len())
            .map_err(|_| GraphError::Capacity)?;
        for node in graph.nodes() {
            let links = nodes.get(&node.id()).ok_or(GraphError::MissingNode)?.links;
            let p = node.position();
            self.nodes.push((p.x(), p.y(), Reverse(node.id()), links));
        }
        self.nodes.sort_unstable();
        let stacked = &mut self.stacked;
        self.nodes
            .dedup_by(|(x, y, Reverse(id), pins), (a, b, Reverse(top), other)| {
                if x != a || y != b || pins != other {
                    return false;
                }
                let same = graph
                    .node(*id)
                    .zip(graph.node(*top))
                    .is_some_and(|(lower, upper)| {
                        upper.properties().enabled
                            && upper.properties() == lower.properties()
                            && upper.kind() == lower.kind()
                            && upper.title() == lower.title()
                    });
                if same {
                    stacked.push((*top, *id));
                }
                same
            });
        self.stacked.sort_unstable();
        self.nodes.sort_unstable_by_key(|entry| entry.2.0);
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

    pub(super) fn nodes<'a>(&'a self, graph: &'a Graph) -> impl Iterator<Item = &'a Node> {
        self.nodes.iter().filter_map(|entry| graph.node(entry.2.0))
    }
    pub(super) fn wires<'a>(
        &'a self,
        wires: &'a BTreeMap<EdgeId, WirePaint>,
    ) -> impl Iterator<Item = &'a WirePaint> {
        self.wires.iter().filter_map(|entry| wires.get(&entry.1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GraphView, Scene};
    use crate::studio::GraphTab;
    use std::cell::Cell;
    use visual::graph::{Edit, Endpoint, GraphError, Kind, Node, NodeId, Pin, Position, Session};
    #[test]
    fn stacked_nodes_and_wires_reappear_after_translation() -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        let mut sources = Vec::new();
        for _ in 0..2 {
            let source = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Health, Position::new(0, 0)),
                )?
                .ok_or(GraphError::MissingNode)?;
            sources.push(source);
            let sink = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Subtract, Position::new(250, 0)),
                )?
                .ok_or(GraphError::MissingNode)?;
            session.apply(
                session.revision(),
                Edit::Connect(
                    Endpoint {
                        node: source,
                        pin: Pin::Value,
                    },
                    Endpoint {
                        node: sink,
                        pin: Pin::Left,
                    },
                ),
            )?;
        }
        let lower = sources.first().copied().ok_or(GraphError::MissingNode)?;
        let top = sources.last().copied().ok_or(GraphError::MissingNode)?;
        let mut scene = Scene::default();
        let mut check = |s: &Session, nodes, wires| -> Result<(), GraphError> {
            scene.sync(&GraphView {
                graph: s.graph(),
                tab: GraphTab::Event,
                zoom: &Cell::new(100),
                snap: false,
                revision: s.revision(),
                selected: &[],
                selected_frame: None,
                camera: Default::default(),
                minimap: true,
                popup_open: false,
            })?;
            assert_eq!(scene.order.nodes(s.graph()).count(), nodes);
            assert_eq!(scene.order.wires(&scene.wires).count(), wires);
            assert_eq!(s.graph().nodes().count(), 4);
            assert_eq!(s.graph().edges().count(), 2);
            assert!(scene.order.nodes(s.graph()).any(|node| node.id() == top));
            assert!(!scene.order.is_selected(top, &[]));
            assert!(scene.order.is_selected(top, &[top]));
            assert_eq!(scene.order.is_selected(top, &[lower]), nodes == 2);
            Ok(())
        };
        check(&session, 2, 1)?;
        session.apply(session.revision(), Edit::Move(top, Position::new(20, 0)))?;
        check(&session, 3, 2)?;
        session.undo(session.revision())?;
        check(&session, 2, 1)?;
        session.apply(
            session.revision(),
            Edit::Rename(top, "Changed title with greater width".into()),
        )?;
        check(&session, 3, 2)?;
        Ok(())
    }

    #[test]
    fn collapsed_stacks_keep_identities_through_group_edits_and_history() -> Result<(), GraphError>
    {
        let mut session = Session::new(32, 128)?;
        for _ in 0..6 {
            let source = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Health, Position::new(0, 0)),
                )?
                .ok_or(GraphError::MissingNode)?;
            let sink = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Subtract, Position::new(250, 0)),
                )?
                .ok_or(GraphError::MissingNode)?;
            let endpoint = |node, pin| Endpoint { node, pin };
            session.apply(
                session.revision(),
                Edit::Connect(endpoint(source, Pin::Value), endpoint(sink, Pin::Left)),
            )?;
        }
        let ids: Vec<_> = session.graph().nodes().map(Node::id).collect();
        let links: Vec<_> = session.graph().edges().collect();
        let mut scene = Scene::default();
        let mut drawn = |s: &Session| -> Result<(Vec<NodeId>, usize), GraphError> {
            scene.sync(&GraphView {
                graph: s.graph(),
                tab: GraphTab::Event,
                zoom: &Cell::new(100),
                snap: false,
                revision: s.revision(),
                selected: &[],
                selected_frame: None,
                camera: Default::default(),
                minimap: true,
                popup_open: false,
            })?;
            Ok((
                scene.order.nodes(s.graph()).map(Node::id).collect(),
                scene.order.wires(&scene.wires).count(),
            ))
        };
        let tops: Vec<_> = ids.iter().rev().take(2).rev().copied().collect();
        assert_eq!(drawn(&session)?, (tops.clone(), 1));

        let moves = ids
            .iter()
            .map(|id| {
                let node = session.graph().node(*id).ok_or(GraphError::MissingNode)?;
                let p = node.position();
                Ok((*id, Position::new(p.x() + 40, p.y() + 60)))
            })
            .collect::<Result<Vec<_>, GraphError>>()?;
        session.move_nodes(session.revision(), moves)?;
        assert_eq!(drawn(&session)?, (tops.clone(), 1));
        assert!(session.graph().edges().eq(links.iter().copied()));
        session.undo(session.revision())?;
        assert!(session.graph().nodes().all(|node| node.position().y() == 0));

        let top = *ids.last().ok_or(GraphError::MissingNode)?;
        session.apply(session.revision(), Edit::Delete(top))?;
        let (visible, _) = drawn(&session)?;
        assert!(!visible.contains(&top));
        assert_eq!(session.graph().nodes().count(), ids.len() - 1);
        session.undo(session.revision())?;
        assert_eq!(drawn(&session)?, (tops.clone(), 1));

        session.delete_nodes(session.revision(), &ids)?;
        assert_eq!(drawn(&session)?, (Vec::new(), 0));
        session.undo(session.revision())?;
        assert_eq!(drawn(&session)?, (tops, 1));
        assert!(
            session
                .graph()
                .nodes()
                .map(Node::id)
                .eq(ids.iter().copied())
        );
        assert!(session.graph().edges().eq(links.iter().copied()));
        Ok(())
    }
}
