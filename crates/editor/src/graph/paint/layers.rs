// iced_wgpu draws one layer as quads, then meshes, then text. Nodes that
// overlap therefore need separate layers, otherwise the text of a covered
// node is painted above the covering body. Non-overlapping nodes share one.
use iced::Rectangle;
use visual::graph::{GraphError, NodeId};

// Every mesh layer is a render pass. Planning runs from the top of the
// painter order, so a saturated plan only merges the most deeply covered nodes.
const MAX_BREAKS: usize = 63;

#[derive(Default)]
pub(super) struct Batches {
    nodes: Vec<(NodeId, Rectangle)>,
    // Exclusive batch ends, discovered from the top of the painter order.
    breaks: Vec<usize>,
}

impl Batches {
    pub(super) fn plan(
        &mut self,
        visible: impl Iterator<Item = (NodeId, Rectangle)>,
    ) -> Result<(), GraphError> {
        self.nodes.clear();
        self.breaks.clear();
        for entry in visible {
            self.nodes
                .try_reserve(1)
                .map_err(|_| GraphError::Capacity)?;
            self.nodes.push(entry);
        }
        self.breaks
            .try_reserve(MAX_BREAKS)
            .map_err(|_| GraphError::Capacity)?;
        let mut end = self.nodes.len();
        for index in (0..self.nodes.len()).rev() {
            if self.breaks.len() == MAX_BREAKS {
                break;
            }
            let Some(((_, rect), above)) = self
                .nodes
                .get(index..end)
                .and_then(|batch| batch.split_first())
            else {
                break;
            };
            if above.iter().any(|(_, other)| rect.intersects(other)) {
                end = index + 1;
                self.breaks.push(end);
            }
        }
        Ok(())
    }

    /// Bottom-to-top batches. Members of an unsaturated batch never overlap.
    pub(super) fn iter(&self) -> impl Iterator<Item = &[(NodeId, Rectangle)]> {
        let starts = std::iter::once(0).chain(self.breaks.iter().rev().copied());
        let ends = self
            .breaks
            .iter()
            .rev()
            .copied()
            .chain(std::iter::once(self.nodes.len()));
        starts
            .zip(ends)
            .filter_map(|(start, end)| self.nodes.get(start..end))
            .filter(|batch| !batch.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Edit, Kind, Position, Session};

    fn plan(origins: &[f32]) -> Result<Vec<usize>, GraphError> {
        let mut session = Session::new(128, 256)?;
        let mut nodes = Vec::new();
        for x in origins {
            let id = session
                .apply(
                    session.revision(),
                    Edit::Add(Kind::Health, Position::new(0, 0)),
                )?
                .ok_or(GraphError::MissingNode)?;
            let rect = Rectangle {
                x: *x,
                y: 0.0,
                width: 100.0,
                height: 50.0,
            };
            nodes.push((id, rect));
        }
        let mut batches = Batches::default();
        batches.plan(nodes.iter().copied())?;
        let order: Vec<_> = batches.iter().flatten().copied().collect();
        assert_eq!(order, nodes);
        Ok(batches.iter().map(<[_]>::len).collect())
    }

    #[test]
    fn disjoint_nodes_share_a_layer() -> Result<(), GraphError> {
        assert_eq!(plan(&[])?, []);
        assert_eq!(plan(&[0.0, 200.0, 400.0])?, [3]);
        Ok(())
    }

    #[test]
    fn a_covering_node_starts_a_new_layer() -> Result<(), GraphError> {
        assert_eq!(plan(&[0.0, 50.0])?, [1, 1]);
        assert_eq!(plan(&[0.0, 300.0, 50.0])?, [1, 2]);
        assert_eq!(plan(&[0.0, 50.0, 100.0, 150.0])?, [1, 1, 1, 1]);
        Ok(())
    }

    #[test]
    fn saturation_bounds_layers_and_keeps_the_top_exact() -> Result<(), GraphError> {
        let sizes = plan(&[0.0; 100])?;
        assert_eq!(sizes.len(), MAX_BREAKS + 1);
        assert_eq!(sizes.first(), Some(&(100 - MAX_BREAKS)));
        assert!(sizes.iter().skip(1).all(|size| *size == 1));
        Ok(())
    }
}
