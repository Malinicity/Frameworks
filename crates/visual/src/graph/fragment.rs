use super::{Graph, GraphError, NodeId, NodeTemplate, Pin, Position};

#[derive(Clone, Copy, Debug)]
pub(super) struct InternalLink {
    pub from: usize,
    pub output: Pin,
    pub to: usize,
    pub input: Pin,
}

/// Detached induced subgraph. Only capture from an admitted graph can construct it.
#[derive(Clone, Debug)]
pub struct Fragment {
    pub(super) nodes: Vec<NodeTemplate>,
    pub(super) links: Vec<InternalLink>,
    origin: Position,
}

pub(super) fn validate_selection(graph: &Graph, ids: &[NodeId]) -> Result<(), GraphError> {
    if ids.is_empty() {
        return Err(GraphError::NoChange);
    }
    if ids.windows(2).any(|pair| matches!(pair, [a, b] if a >= b)) {
        return Err(GraphError::InvalidSelection);
    }
    for id in ids {
        graph.node(*id).ok_or(GraphError::MissingNode)?;
    }
    Ok(())
}

impl Fragment {
    pub fn capture(graph: &Graph, ids: &[NodeId]) -> Result<Self, GraphError> {
        validate_selection(graph, ids)?;
        let mut nodes = Vec::new();
        nodes
            .try_reserve_exact(ids.len())
            .map_err(|_| GraphError::Capacity)?;
        let mut x = i32::MAX;
        let mut y = i32::MAX;
        for id in ids {
            let node = graph.node(*id).ok_or(GraphError::MissingNode)?;
            x = x.min(node.position().x());
            y = y.min(node.position().y());
            nodes.push(node.template());
        }
        let internal = |link: &super::Link| {
            ids.binary_search(&link.from.node).is_ok() && ids.binary_search(&link.to.node).is_ok()
        };
        let mut links = Vec::new();
        links
            .try_reserve_exact(graph.edges().filter(internal).count())
            .map_err(|_| GraphError::Capacity)?;
        for link in graph.edges().filter(internal) {
            links.push(InternalLink {
                from: ids
                    .binary_search(&link.from.node)
                    .map_err(|_| GraphError::MissingNode)?,
                output: link.from.pin,
                to: ids
                    .binary_search(&link.to.node)
                    .map_err(|_| GraphError::MissingNode)?,
                input: link.to.pin,
            });
        }
        Ok(Self {
            nodes,
            links,
            origin: Position::new(x, y),
        })
    }

    /// The kind of every captured node.
    pub fn kinds(&self) -> impl Iterator<Item = super::Kind> + '_ {
        self.nodes.iter().map(NodeTemplate::kind)
    }

    /// Re-derive the contracts of captured nodes that refer to declarations.
    pub(crate) fn resolve(
        &mut self,
        resolve: impl Fn(super::Kind) -> Option<std::sync::Arc<super::Contract>>,
    ) {
        for node in &mut self.nodes {
            if let Some(contract) = resolve(node.kind) {
                node.resolved = Some(contract);
            }
        }
    }

    pub const fn origin(&self) -> Position {
        self.origin
    }
}
