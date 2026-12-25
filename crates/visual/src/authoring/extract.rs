//! Moving a selection of nodes into a body of its own.
//!
//! Collapsing, extracting a function and extracting a macro are the same
//! operation: the connections crossing the selection become the ports of the
//! new body. They differ in what declares the body and in what execution may
//! cross it.

mod cut;

use super::diagnostics::suspends;
use super::plan::{Draft, Extraction};
use super::{Authoring, SelectionError, StructureError};
use crate::document::{GraphId, NamedGraph};
use crate::graph::{
    Counters, EdgeRecord, Given, GraphData, GraphError, Kind, Literal, NodeId, NodeRecord,
    NodeTemplate, Pin, Position, Properties, ValueType, Wire,
};
use crate::semantic::{Carries, Function, Macro, Port, Receiver, Source, Tunnel};
use cut::{Crossing, Cut};

/// How far the tunnel nodes of a new body stand from the nodes moved into it.
const MARGIN: i32 = 280;

fn refused(error: SelectionError) -> StructureError {
    StructureError::Selection(error)
}

/// The declaration of a new body: the node that uses it, the nodes that stand
/// for its boundary inside it, and the pin each crossing connects to.
struct Boundary {
    usage: Kind,
    entry: Kind,
    exit: Kind,
    /// For each input crossing: the pin on the using node and inside.
    inputs: Vec<(Pin, Pin)>,
    /// For each output crossing: the pin inside and on the using node.
    outputs: Vec<(Pin, Pin)>,
}

impl Authoring {
    pub(super) fn extract(
        &self,
        graph: GraphId,
        nodes: &[NodeId],
        into: Extraction,
    ) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let cut = Cut::of(session.graph(), nodes)?;
        let data = session.snapshot()?;
        let records: Vec<&NodeRecord> = data
            .nodes
            .iter()
            .filter(|record| cut.holds(record.id))
            .collect();
        admit_kinds(self, &records, into)?;
        if into == Extraction::Function {
            cut.admit_call()?;
        }

        let mut draft = self.draft();
        let body = draft.allocate_graph()?;
        let (boundary, name) = self.declare(&mut draft, &cut, graph, body, into)?;
        // Collapsed graphs that came along now belong to the new body.
        let mut collapsed = Vec::new();
        for item in &mut draft.symbols.macros {
            let moved = records.iter().any(|r| r.kind == Kind::Expand(item.id));
            if moved && item.parent == Some(graph) {
                item.parent = Some(body);
                collapsed.push(item.graph);
            }
        }
        for record in &records {
            draft.symbols.visible(record.kind, body)?;
        }
        self.admit_moved(&draft, collapsed)?;

        let content = body_data(&data, &records, &cut, &boundary, into);
        let named = NamedGraph {
            id: body,
            name,
            data: content,
        };
        draft.insert.push((self.index(graph)? + 1, named));

        let name_of = |id: GraphId| {
            let inserted = draft.insert.iter().find(|(_, named)| named.id == id);
            match inserted {
                Some((_, named)) => Some(&*named.name),
                None => self.name(id),
            }
        };
        let contract = draft.symbols.contract(boundary.usage, name_of);
        let contract = contract.ok_or(GraphError::Unresolved)?;
        let template = NodeTemplate::resolved(boundary.usage, center(&records), contract);
        let rewrite = draft.rewrite(graph)?;
        rewrite.delete.extend(cut.selected.iter().copied());
        rewrite.insert.push(template);
        for (crossing, (outside, _)) in cut.inputs.iter().zip(&boundary.inputs) {
            for source in &crossing.outside {
                let to = Wire::Inserted(0, *outside);
                rewrite.moved.push((Wire::Existing(*source), to));
            }
        }
        for (crossing, (_, outside)) in cut.outputs.iter().zip(&boundary.outputs) {
            for target in &crossing.outside {
                let from = Wire::Inserted(0, *outside);
                rewrite.moved.push((from, Wire::Existing(*target)));
            }
        }
        draft.outcome.graph = Some(body);
        Ok(draft)
    }

    /// What is inside the collapsed graphs that moved, at any depth, must
    /// still see what it names from where those graphs now are.
    fn admit_moved(&self, draft: &Draft, mut pending: Vec<GraphId>) -> Result<(), StructureError> {
        while let Some(graph) = pending.pop() {
            let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
            for node in session.graph().nodes() {
                draft.symbols.visible(node.kind(), graph)?;
                if let Kind::Expand(id) = node.kind() {
                    let inner = draft.symbols.expansion(id);
                    let inner = inner.filter(|item| item.parent == Some(graph));
                    pending.extend(inner.map(|item| item.graph));
                }
            }
        }
        Ok(())
    }

    /// Declare what the new body is the body of. Returns its boundary and the
    /// name of its graph.
    fn declare(
        &self,
        draft: &mut Draft,
        cut: &Cut,
        from: GraphId,
        body: GraphId,
        into: Extraction,
    ) -> Result<(Boundary, Box<str>), StructureError> {
        let id = draft.allocate()?;
        draft.outcome.symbol = Some(id);
        if into == Extraction::Function {
            let owner = draft.symbols.context(from);
            let free = self.free_symbol_name("function");
            // Parameters and results share one namespace with what the body sees.
            let mut taken = draft.symbols.names_visible(owner, &|id| self.name(id))?;
            taken.push(free.clone());
            let inputs = data_ports(draft, &cut.inputs, &mut taken)?;
            let outputs = data_ports(draft, &cut.outputs, &mut taken)?;
            let name = match owner.and_then(|class| draft.symbols.class(class)) {
                Some(class) => {
                    let mut qualified = String::from(&*class.name);
                    qualified.push('.');
                    qualified.push_str(&free);
                    qualified.into()
                }
                None => free,
            };
            let boundary = Boundary {
                usage: Kind::Call(id),
                entry: Kind::Entry(id),
                exit: Kind::Return(id),
                inputs: call_pins(&cut.inputs, &inputs),
                outputs: call_pins(&cut.outputs, &outputs),
            };
            let mut function = Function::new(id, body);
            function.owner = owner;
            if owner.is_some_and(|class| !draft.symbols.runs_as(class, from)) {
                function.receiver = Receiver::Static;
            }
            function.inputs = inputs;
            function.outputs = outputs;
            draft.symbols.functions.push(function);
            return Ok((boundary, name));
        }
        let inputs = tunnels_for(draft, &cut.inputs)?;
        let outputs = tunnels_for(draft, &cut.outputs)?;
        let same = |tunnels: &[Tunnel]| {
            let pins = tunnels.iter().map(|tunnel| Pin::Port(tunnel.id));
            pins.map(|pin| (pin, pin)).collect()
        };
        let boundary = Boundary {
            usage: Kind::Expand(id),
            entry: Kind::Inputs(id),
            exit: Kind::Outputs(id),
            inputs: same(&inputs),
            outputs: same(&outputs),
        };
        let (parent, name) = match into {
            Extraction::Collapse => (Some(from), self.free_body_name(draft, "Collapsed")),
            _ => (None, self.free_symbol_name("macro")),
        };
        draft.symbols.macros.push(Macro {
            source: Source::Here,
            id,
            graph: body,
            parent,
            inputs,
            outputs,
        });
        Ok((boundary, name))
    }
}

fn admit_kinds(
    document: &Authoring,
    records: &[&NodeRecord],
    into: Extraction,
) -> Result<(), StructureError> {
    for record in records {
        if into == Extraction::Function && suspends(document, record.kind) {
            return Err(refused(SelectionError::Effects));
        }
        match record.kind {
            Kind::Entry(_) | Kind::Return(_) | Kind::Inputs(_) | Kind::Outputs(_) => {
                return Err(refused(SelectionError::Boundary));
            }
            kind if kind.begins() && into == Extraction::Function => {
                return Err(refused(SelectionError::Effects));
            }
            kind if kind.begins() => return Err(refused(SelectionError::Boundary)),
            _ => {}
        }
    }
    Ok(())
}

/// Port names taken from the pins that cross, made unique in order against
/// `taken`, which gains each one.
fn names_for(crossings: &[Crossing], taken: &mut Vec<Box<str>>) -> Vec<Box<str>> {
    let mut names: Vec<Box<str>> = Vec::new();
    for crossing in crossings {
        let base: String = crossing
            .label
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .flat_map(char::to_lowercase)
            .take(48)
            .collect();
        let mut name = if crate::semantic::valid_identifier(&base) {
            base
        } else {
            String::from("value")
        };
        let stem = name.len();
        let mut number: u32 = 2;
        while taken
            .iter()
            .any(|other| crate::document::same_name(other, &name))
        {
            name.truncate(stem);
            name.push('_');
            name.push_str(&number.to_string());
            number = number.saturating_add(1);
        }
        taken.push(name.as_str().into());
        names.push(name.into());
    }
    names
}

fn data_ports(
    draft: &mut Draft,
    crossings: &[Crossing],
    taken: &mut Vec<Box<str>>,
) -> Result<Vec<Port>, StructureError> {
    let mut ports = Vec::new();
    for (crossing, name) in crossings.iter().zip(names_for(crossings, taken)) {
        if let ValueType::Data(ty) = crossing.ty {
            ports.push(Port {
                id: draft.allocate()?,
                name,
                default: Literal::default_of(ty),
            });
        }
    }
    Ok(ports)
}

fn tunnels_for(draft: &mut Draft, crossings: &[Crossing]) -> Result<Vec<Tunnel>, StructureError> {
    let mut tunnels = Vec::new();
    for (crossing, name) in crossings.iter().zip(names_for(crossings, &mut Vec::new())) {
        let carries = match crossing.ty {
            ValueType::Data(ty) => Carries::Data(Literal::default_of(ty)),
            _ => Carries::Execution,
        };
        tunnels.push(Tunnel {
            id: draft.allocate()?,
            name,
            carries,
        });
    }
    Ok(tunnels)
}

/// Pins of a call and of its body for each crossing: execution uses the
/// catalog pins, data the declared ports in order.
fn call_pins(crossings: &[Crossing], ports: &[Port]) -> Vec<(Pin, Pin)> {
    let mut ports = ports.iter();
    let pair = |crossing: &Crossing| {
        if crossing.ty == ValueType::Execution {
            // A call is entered where its body returns, and continues where its
            // body begins.
            return Some((Pin::Enter, Pin::Next));
        }
        let port = ports.next()?;
        Some((Pin::Port(port.id), Pin::Port(port.id)))
    };
    crossings.iter().filter_map(pair).collect()
}

fn center(records: &[&NodeRecord]) -> Position {
    let xs = records.iter().map(|record| record.position.x());
    let ys = records.iter().map(|record| record.position.y());
    let middle = |low: Option<i32>, high: Option<i32>| match (low, high) {
        (Some(low), Some(high)) => low.midpoint(high),
        _ => 0,
    };
    Position::new(
        middle(xs.clone().min(), xs.max()),
        middle(ys.clone().min(), ys.max()),
    )
}

fn body_data(
    data: &GraphData,
    records: &[&NodeRecord],
    cut: &Cut,
    boundary: &Boundary,
    into: Extraction,
) -> GraphData {
    let index = |id: usize| records.iter().position(|record| record.id == id);
    let entry = records.len();
    let exit = entry + 1;
    let mut nodes: Vec<NodeRecord> = records
        .iter()
        .enumerate()
        .map(|(id, record)| {
            let mut held = NodeRecord {
                id,
                ..(*record).clone()
            };
            held.renumber(&index);
            held
        })
        .collect();
    let left = records.iter().map(|record| record.position.x()).min();
    let right = records.iter().map(|record| record.position.x()).max();
    let top = center(records).y();
    let at = |x: Option<i32>, offset: i32| {
        let x = match x {
            Some(x) => x.saturating_add(offset),
            None => offset,
        };
        Position::new(x, top)
    };
    for (id, kind, position) in [
        (entry, boundary.entry, at(left, -MARGIN)),
        (exit, boundary.exit, at(right, MARGIN)),
    ] {
        nodes.push(NodeRecord {
            id,
            kind,
            title: None,
            position,
            properties: Properties::default(),
            trigger: None,
            literal: None,
            given: Given::default(),
        });
    }
    let mut links: Vec<((usize, Pin), (usize, Pin))> = Vec::new();
    for edge in &data.edges {
        if let (Some(from), Some(to)) = (index(edge.from.0), index(edge.to.0)) {
            links.push(((from, edge.from.1), (to, edge.to.1)));
        }
    }
    for (crossing, (_, inside)) in cut.inputs.iter().zip(&boundary.inputs) {
        for target in &crossing.inside {
            if let Some(to) = index(target.node.number()) {
                links.push(((entry, *inside), (to, target.pin)));
            }
        }
    }
    let mut returned = false;
    for (crossing, (inside, _)) in cut.outputs.iter().zip(&boundary.outputs) {
        let execution = crossing.ty == ValueType::Execution;
        let pin = if execution && into == Extraction::Function {
            returned = true;
            Pin::Enter
        } else {
            *inside
        };
        for source in &crossing.inside {
            if let Some(from) = index(source.node.number()) {
                links.push(((from, source.pin), (exit, pin)));
            }
        }
    }
    if into == Extraction::Function
        && !returned
        && let Some((node, pin)) = cut.open_end
        && let Some(from) = index(node.number())
    {
        links.push(((from, pin), (exit, Pin::Enter)));
    }
    let edges: Vec<EdgeRecord> = links
        .into_iter()
        .zip(1..)
        .map(|((from, to), id)| EdgeRecord { id, from, to })
        .collect();
    GraphData {
        counters: Counters {
            nodes: nodes.len(),
            edges: edges.last().map_or(0, |edge| edge.id),
            frames: 0,
        },
        nodes,
        edges,
        frames: Vec::new(),
    }
}
