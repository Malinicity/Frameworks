//! Replacing one use of a macro or collapsed graph with the nodes of its body,
//! connected as the use was.

use super::plan::Draft;
use super::removal::{Renamed, remap};
use super::{Authoring, SelectionError, StructureError};
use crate::document::GraphId;
use crate::graph::{
    Endpoint, Graph, GraphData, GraphError, Kind, NodeId, NodeTemplate, Pin, Position, SymbolId,
    ValueType, Wire,
};

fn refused(error: SelectionError) -> StructureError {
    StructureError::Selection(error)
}

impl Authoring {
    pub(super) fn expand_node(&self, graph: GraphId, id: NodeId) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        let Kind::Expand(used) = node.kind() else {
            return Err(refused(SelectionError::NotExpandable));
        };
        let item = self.symbols.expansion(used).ok_or(GraphError::Unresolved)?;
        let body = self.session(item.graph).ok_or(GraphError::StaleRevision)?;
        let data = body.snapshot()?;
        let mut draft = self.draft();
        let renamed = self.settle_nested(&mut draft, graph, item.graph, node.kind(), used)?;
        let rename = |symbol: SymbolId| remap(&renamed, symbol);

        let moved: Vec<_> = data
            .nodes
            .iter()
            .filter(|record| !matches!(record.kind, Kind::Inputs(_) | Kind::Outputs(_)))
            .collect();
        let lowest = |axis: fn(Position) -> i32| {
            // Unused when the body holds nothing to move.
            let values = moved.iter().map(|record| axis(record.position));
            values.fold(i32::MAX, i32::min)
        };
        let origin = Position::new(lowest(Position::x), lowest(Position::y));
        let at = node.position();
        let mut templates = Vec::new();
        for record in &moved {
            let kind = record.kind.renamed(rename);
            draft.symbols.visible(kind, graph)?;
            let offset = |value: i32, from: i32, to: i32| {
                let moved = i64::from(to) + i64::from(value) - i64::from(from);
                i32::try_from(moved).map_err(|_| GraphError::Exhausted)
            };
            let position = Position::new(
                offset(record.position.x(), origin.x(), at.x())?,
                offset(record.position.y(), origin.y(), at.y())?,
            );
            let mut template = NodeTemplate::recorded(record, kind, position).revalued(&rename);
            if kind.is_resolved() {
                let contract = draft.symbols.contract(kind, |id| {
                    let inserted = draft.insert.iter().find(|(_, named)| named.id == id);
                    match inserted {
                        Some((_, named)) => Some(&*named.name),
                        None => self.name(id),
                    }
                });
                template = template.with_contract(contract.ok_or(GraphError::Unresolved)?);
            }
            templates.push(template);
        }
        let index = |number: usize| moved.iter().position(|record| record.id == number);
        let inlining = Inlining {
            data: &data,
            host: session.graph(),
            usage: id,
        };
        let connect = inlining.connections(index, &rename)?;
        let rewrite = draft.rewrite(graph)?;
        rewrite.delete.push(id);
        rewrite.insert = templates;
        rewrite.moved = connect;
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }

    /// Give the collapsed graphs inside the body a place in `graph`. A body
    /// that leaves with its only use hands them over; a body that stays keeps
    /// its own, and the expansion takes copies.
    fn settle_nested(
        &self,
        draft: &mut Draft,
        graph: GraphId,
        body: GraphId,
        kind: Kind,
        used: SymbolId,
    ) -> Result<Renamed, StructureError> {
        let host = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let uses = host.graph().nodes().filter(|n| n.kind() == kind).count();
        let collapsed = self.symbols.expansion(used).and_then(|item| item.parent);
        let mut renamed = Renamed::new();
        if collapsed.is_some() && uses == 1 {
            for nested in &mut draft.symbols.macros {
                if nested.parent == Some(body) {
                    nested.parent = Some(graph);
                }
            }
            draft.remove_body(body);
            return Ok(renamed);
        }
        let inside = self.symbols.macros.iter();
        for nested in inside.filter(|nested| nested.parent == Some(body)) {
            let name = self.name(nested.graph).ok_or(GraphError::StaleRevision)?;
            let name = self.free_body_name(draft, name);
            self.copy_body(draft, &mut renamed, nested.graph, name, Some(graph))?;
        }
        Ok(renamed)
    }
}

struct Inlining<'a> {
    data: &'a GraphData,
    host: &'a Graph,
    /// The node being replaced.
    usage: NodeId,
}

impl Inlining<'_> {
    fn connections(
        &self,
        index: impl Fn(usize) -> Option<usize>,
        rename: &impl Fn(SymbolId) -> SymbolId,
    ) -> Result<Vec<(Wire, Wire)>, StructureError> {
        let pin = |pin: Pin| match pin {
            Pin::Port(symbol) => Pin::Port(rename(symbol)),
            other => other,
        };
        let boundary = |number: usize| {
            let found = self.data.nodes.iter().find(|record| record.id == number);
            found.map(|record| record.kind)
        };
        let outside: Vec<_> = self.host.edges().collect();
        let mut connect = Vec::new();
        let mut entered: Vec<Pin> = Vec::new();
        let mut supplied: Vec<Pin> = Vec::new();
        for edge in &self.data.edges {
            let from = index(edge.from.0);
            let to = index(edge.to.0);
            match (from, to) {
                (Some(from), Some(to)) => connect.push((
                    Wire::Inserted(from, pin(edge.from.1)),
                    Wire::Inserted(to, pin(edge.to.1)),
                )),
                (None, Some(to)) => {
                    let Some(Kind::Inputs(_)) = boundary(edge.from.0) else {
                        return Err(refused(SelectionError::OpenTunnel));
                    };
                    let tunnel = edge.from.1;
                    let execution = self.tunnel_type(tunnel) == Some(ValueType::Execution);
                    if execution && entered.contains(&tunnel) {
                        return Err(refused(SelectionError::OpenTunnel));
                    }
                    let arriving = Endpoint {
                        node: self.usage,
                        pin: tunnel,
                    };
                    // Every path that entered the use enters what the tunnel led to.
                    let before = connect.len();
                    let target = Wire::Inserted(to, pin(edge.to.1));
                    let sources = outside.iter().filter(|link| link.to == arriving);
                    connect.extend(sources.map(|link| (Wire::Existing(link.from), target)));
                    if connect.len() == before && !execution {
                        return Err(refused(SelectionError::OpenTunnel));
                    }
                    entered.push(tunnel);
                }
                (Some(from), None) => {
                    let leaving = Endpoint {
                        node: self.usage,
                        pin: edge.to.1,
                    };
                    for link in outside.iter().filter(|link| link.from == leaving) {
                        let source = Wire::Inserted(from, pin(edge.from.1));
                        connect.push((source, Wire::Existing(link.to)));
                    }
                    supplied.push(edge.to.1);
                }
                (None, None) => return Err(refused(SelectionError::OpenTunnel)),
            }
        }
        // A value the outside reads must have been produced inside.
        for link in outside.iter().filter(|link| link.from.node == self.usage) {
            let data = self.tunnel_type(link.from.pin) != Some(ValueType::Execution);
            if data && !supplied.contains(&link.from.pin) {
                return Err(refused(SelectionError::OpenTunnel));
            }
        }
        Ok(connect)
    }

    fn tunnel_type(&self, pin: Pin) -> Option<ValueType> {
        let node = self.host.node(self.usage)?;
        node.input_type(pin).or_else(|| node.output_type(pin))
    }
}
