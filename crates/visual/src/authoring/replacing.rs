//! Putting a node that has a meaning in the place of one that never had any.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::GraphId;
use crate::graph::{
    DataType, Endpoint, GraphError, Kind, NodeId, NodeTemplate, Relation, Rewrite, Wire,
};

/// What an unstated comparison may have meant.
const COMPARED: [Kind; 6] = [
    Kind::Relate(Relation::LessOrEqual, DataType::Float),
    Kind::Relate(Relation::Less, DataType::Float),
    Kind::Relate(Relation::Equal, DataType::Float),
    Kind::Relate(Relation::NotEqual, DataType::Float),
    Kind::Relate(Relation::Greater, DataType::Float),
    Kind::Relate(Relation::GreaterOrEqual, DataType::Float),
];

/// The nodes that can take the place of one of `kind`, a node of the first
/// catalog that the compiler refuses. Those without any name gameplay that is
/// declared by each project.
pub const fn replacements(kind: Kind) -> &'static [Kind] {
    match kind {
        Kind::Compare => &COMPARED,
        Kind::Constant => &[Kind::Literal(DataType::Float)],
        Kind::Boolean => &[Kind::Literal(DataType::Boolean)],
        _ => &[],
    }
}

impl Authoring {
    /// Put a node of `kind` where `node` is, with its wires, its place in the
    /// comments and its properties.
    pub(super) fn replace(
        &self,
        graph: GraphId,
        node: NodeId,
        kind: Kind,
    ) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let content = session.graph();
        let old = content.node(node).ok_or(GraphError::MissingNode)?;
        if !replacements(old.kind()).contains(&kind) {
            return Err(StructureError::Unavailable);
        }
        let mut template = NodeTemplate::new(kind, old.position());
        template.keep(old);
        let mut rewrite = Rewrite {
            delete: Vec::from([node]),
            insert: Vec::from([template]),
            heirs: Vec::from([(node, 0)]),
            ..Rewrite::default()
        };
        let end = |at: Endpoint| {
            if at.node == node {
                Wire::Inserted(0, at.pin)
            } else {
                Wire::Existing(at)
            }
        };
        let touching = content.edges();
        let touching = touching.filter(|link| link.from.node == node || link.to.node == node);
        rewrite
            .moved
            .extend(touching.map(|link| (end(link.from), end(link.to))));
        let mut draft = self.draft();
        draft.rewrites.push((graph, rewrite));
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }
}
