//! Pasting a selection that holds collapsed graphs. A collapsed graph belongs
//! to the one node that stands for it, so a copy of that node takes a copy of
//! the body, declared and placed in the same step.

use super::plan::Draft;
use super::removal::{Renamed, remap};
use super::{Authoring, StructureError};
use crate::document::GraphId;
use crate::graph::{
    Fragment, FramePaste, GraphError, Kind, NodeId, NodeTemplate, Pin, Position, Wire,
};

impl Authoring {
    /// Whether a node of `kind` stands for a collapsed graph.
    pub(super) fn owns_body(&self, kind: Kind) -> bool {
        let Kind::Expand(id) = kind else {
            return false;
        };
        let item = self.symbols.expansion(id);
        item.is_some_and(|item| item.parent.is_some())
    }

    pub(super) fn paste_with_bodies(
        &mut self,
        graph: GraphId,
        fragment: &Fragment,
        position: Position,
    ) -> Result<Vec<NodeId>, StructureError> {
        let mut draft = self.draft();
        let mut copied = Vec::new();
        for template in fragment.placed(position)? {
            let kind = template.kind();
            let mut renamed = Renamed::new();
            if self.owns_body(kind)
                && let Some(body) = kind.symbol().and_then(|id| self.symbols.expansion(id))
            {
                let base = self.name(body.graph).ok_or(GraphError::StaleRevision)?;
                let name = self.free_body_name(&draft, base);
                self.copy_body(&mut draft, &mut renamed, body.graph, name, Some(graph))?;
            }
            copied.push((template, renamed));
        }
        let mut templates = Vec::new();
        for (template, renamed) in &copied {
            let kind = template.kind().renamed(|id| remap(renamed, id));
            let name_of = |id: GraphId| {
                let inserted = draft.insert.iter().find(|(_, named)| named.id == id);
                match inserted {
                    Some((_, named)) => Some(&*named.name),
                    None => self.name(id),
                }
            };
            let contract = draft.symbols.contract(kind, name_of);
            let template = template.rebound(kind, contract);
            templates.push(template.revalued(&|id| remap(renamed, id)));
        }
        let pin = |node: usize, pin: Pin| match (pin, copied.get(node)) {
            (Pin::Port(id), Some((_, renamed))) => Pin::Port(remap(renamed, id)),
            _ => pin,
        };
        let links = fragment.internal().map(|(from, output, to, input)| {
            (
                Wire::Inserted(from, pin(from, output)),
                Wire::Inserted(to, pin(to, input)),
            )
        });
        let links = links.collect();
        let frames = FramePaste::of(fragment, position)?;
        self.insert_copies(graph, draft, templates, links, frames)
    }

    /// Commit `draft` with `templates` added to `graph`, and give the nodes.
    pub(super) fn insert_copies(
        &mut self,
        graph: GraphId,
        mut draft: Draft,
        templates: Vec<NodeTemplate>,
        links: Vec<(Wire, Wire)>,
        frames: FramePaste,
    ) -> Result<Vec<NodeId>, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let before: Vec<NodeId> = session.graph().nodes().map(|node| node.id()).collect();
        let rewrite = draft.rewrite(graph)?;
        rewrite.insert = templates;
        rewrite.connect = links;
        rewrite.frames = frames;
        let plan = self.consequences(draft)?;
        self.commit(plan)?;
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let nodes = session.graph().nodes().map(|node| node.id());
        Ok(nodes.filter(|id| !before.contains(id)).collect())
    }
}
