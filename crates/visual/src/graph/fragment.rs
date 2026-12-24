use super::{FrameRect, Graph, GraphError, NodeId, NodeTemplate, Pin, Position};

#[derive(Clone, Copy, Debug)]
pub(super) struct InternalLink {
    pub from: usize,
    pub output: Pin,
    pub to: usize,
    pub input: Pin,
}

/// A comment frame all of whose members were captured.
#[derive(Clone, Debug)]
pub(super) struct Captured {
    pub title: Box<str>,
    pub rect: FrameRect,
    /// Positions of the members among the captured nodes.
    pub members: Vec<usize>,
}

/// Detached induced subgraph. Only capture from an admitted graph can construct it.
#[derive(Clone, Debug)]
pub struct Fragment {
    pub(super) nodes: Vec<NodeTemplate>,
    pub(super) links: Vec<InternalLink>,
    pub(super) frames: Vec<Captured>,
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

/// Comment frames a rewrite adds around nodes it inserts.
#[derive(Clone, Debug, Default)]
pub(crate) struct FramePaste {
    pub(super) frames: Vec<Captured>,
}

impl FramePaste {
    /// The frames of `fragment` as they lie when it is pasted at `position`.
    pub(crate) fn of(fragment: &Fragment, position: Position) -> Result<Self, GraphError> {
        let dx = i64::from(position.x()) - i64::from(fragment.origin.x());
        let dy = i64::from(position.y()) - i64::from(fragment.origin.y());
        let mut frames = fragment.frames.clone();
        for frame in &mut frames {
            let held = frame.rect.position();
            let x = i32::try_from(i64::from(held.x()) + dx).map_err(|_| GraphError::Exhausted)?;
            let y = i32::try_from(i64::from(held.y()) + dy).map_err(|_| GraphError::Exhausted)?;
            frame.rect = frame.rect.at(Position::new(x, y))?;
        }
        Ok(Self { frames })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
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
            nodes.push(node.template().portable());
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
        let frames = graph.frames().filter_map(|frame| {
            let members: Option<Vec<usize>> = frame
                .members
                .iter()
                .map(|member| ids.binary_search(member).ok())
                .collect();
            Some(Captured {
                title: frame.title.clone(),
                rect: frame.rect,
                members: members.filter(|members| !members.is_empty())?,
            })
        });
        let frames = frames.collect();
        Ok(Self {
            nodes,
            links,
            frames,
            origin: Position::new(x, y),
        })
    }

    /// The captured nodes as they lie when pasted at `position`.
    pub(crate) fn placed(&self, position: Position) -> Result<Vec<NodeTemplate>, GraphError> {
        let moved = |value: i32, to: i32, from: i32| {
            let at = i64::from(value) + i64::from(to) - i64::from(from);
            i32::try_from(at).map_err(|_| GraphError::Exhausted)
        };
        let place = |node: &NodeTemplate| {
            let held = node.position();
            let at = Position::new(
                moved(held.x(), position.x(), self.origin.x())?,
                moved(held.y(), position.y(), self.origin.y())?,
            );
            Ok(NodeTemplate {
                position: at,
                ..node.clone()
            })
        };
        self.nodes.iter().map(place).collect()
    }

    /// The captured connections, between positions among the captured nodes.
    pub(crate) fn internal(&self) -> impl Iterator<Item = (usize, Pin, usize, Pin)> + '_ {
        let links = self.links.iter();
        links.map(|link| (link.from, link.output, link.to, link.input))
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
