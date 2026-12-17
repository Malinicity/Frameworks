//! A document taken apart into the things that can change independently, each
//! addressed by identity, and put back together.
//!
//! Where a node stands is a separate subject from what the node is, so moving
//! it and renaming it are independent. A connection is addressed by the input
//! it arrives at, so two different sources for one input are the same subject.

use crate::document::{DocumentData, GraphId, NamedGraph};
use crate::graph::{
    Counters, EdgeRecord, FrameRecord, GraphData, Kind, Literal, NodeRecord, Pin, Position,
    Properties, SymbolId,
};
use crate::semantic::{
    Class, Enumeration, Function, Import, Macro, Signal, Structure, Symbols, Variable,
};
use std::collections::BTreeMap;

/// What a difference is about.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Subject {
    Declaration(SymbolId),
    Graph(GraphId),
    Node(GraphId, usize),
    Layout(GraphId, usize),
    /// The connection arriving at one input of one node.
    Input(GraphId, usize, Pin),
    Frame(GraphId, usize),
}

impl Subject {
    pub const fn graph(self) -> Option<GraphId> {
        match self {
            Self::Declaration(_) => None,
            Self::Graph(graph)
            | Self::Node(graph, _)
            | Self::Layout(graph, _)
            | Self::Input(graph, _, _)
            | Self::Frame(graph, _) => Some(graph),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Declared {
    Variable(Variable),
    Function(Function),
    Structure(Structure),
    Enumeration(Enumeration),
    Signal(Signal),
    Class(Class),
    Import(Import),
    Macro(Macro),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Value {
    Declaration(Declared),
    Graph(Box<str>),
    Node {
        kind: Kind,
        title: Option<Box<str>>,
        properties: Properties,
        literal: Option<Literal>,
    },
    Layout(Position),
    Input(usize, Pin),
    Frame(FrameRecord),
}

pub(super) type Parts = BTreeMap<Subject, Value>;

pub(super) fn take_apart(data: &DocumentData) -> Parts {
    let mut parts = Parts::new();
    let symbols = &data.symbols;
    let mut declare = |id: SymbolId, declared: Declared| {
        parts.insert(Subject::Declaration(id), Value::Declaration(declared));
    };
    for item in &symbols.variables {
        declare(item.id, Declared::Variable(item.clone()));
    }
    for item in &symbols.functions {
        declare(item.id, Declared::Function(item.clone()));
    }
    for item in &symbols.structures {
        declare(item.id, Declared::Structure(item.clone()));
    }
    for item in &symbols.enumerations {
        declare(item.id, Declared::Enumeration(item.clone()));
    }
    for item in &symbols.signals {
        declare(item.id, Declared::Signal(item.clone()));
    }
    for item in &symbols.classes {
        declare(item.id, Declared::Class(item.clone()));
    }
    for item in &symbols.imports {
        declare(item.id, Declared::Import(item.clone()));
    }
    for item in &symbols.macros {
        declare(item.id, Declared::Macro(item.clone()));
    }
    for named in &data.graphs {
        let graph = named.id;
        parts.insert(Subject::Graph(graph), Value::Graph(named.name.clone()));
        for node in &named.data.nodes {
            let value = Value::Node {
                kind: node.kind,
                title: node.title.clone(),
                properties: node.properties,
                literal: node.literal.clone(),
            };
            parts.insert(Subject::Node(graph, node.id), value);
            let layout = Value::Layout(node.position);
            parts.insert(Subject::Layout(graph, node.id), layout);
        }
        for edge in &named.data.edges {
            let at = Subject::Input(graph, edge.to.0, edge.to.1);
            parts.insert(at, Value::Input(edge.from.0, edge.from.1));
        }
        for frame in &named.data.frames {
            let value = Value::Frame(frame.clone());
            parts.insert(Subject::Frame(graph, frame.id), value);
        }
    }
    parts
}

fn declare(symbols: &mut Symbols, declared: &Declared) {
    match declared.clone() {
        Declared::Variable(item) => symbols.variables.push(item),
        Declared::Function(item) => symbols.functions.push(item),
        Declared::Structure(item) => symbols.structures.push(item),
        Declared::Enumeration(item) => symbols.enumerations.push(item),
        Declared::Signal(item) => symbols.signals.push(item),
        Declared::Class(item) => symbols.classes.push(item),
        Declared::Import(item) => symbols.imports.push(item),
        Declared::Macro(item) => symbols.macros.push(item),
    }
}

/// The document `parts` describe. Graphs keep the order of `local`, followed
/// by those only `external` has; a connection keeps the identity it had.
pub(super) fn put_together(
    parts: &Parts,
    local: &DocumentData,
    external: &DocumentData,
) -> DocumentData {
    let mut merged = DocumentData {
        id: local.id,
        next_graph: local.next_graph.max(external.next_graph),
        next_symbol: local.next_symbol.max(external.next_symbol),
        symbols: Symbols::default(),
        graphs: Vec::new(),
    };
    // Subjects are ordered by identity, so every declaration list comes out
    // in the ascending order a document requires.
    for value in parts.values() {
        if let Value::Declaration(declared) = value {
            declare(&mut merged.symbols, declared);
        }
    }
    let both = local.graphs.iter().chain(
        external
            .graphs
            .iter()
            .filter(|named| !local.graphs.iter().any(|own| own.id == named.id)),
    );
    for source in both {
        let Some(Value::Graph(name)) = parts.get(&Subject::Graph(source.id)) else {
            continue;
        };
        merged.graphs.push(NamedGraph {
            id: source.id,
            name: name.clone(),
            data: graph_data(parts, source.id, local, external),
        });
    }
    merged
}

fn graph_data(
    parts: &Parts,
    graph: GraphId,
    local: &DocumentData,
    external: &DocumentData,
) -> GraphData {
    let find = |data: &DocumentData| {
        let found = data.graphs.iter().find(|named| named.id == graph);
        found.map(|named| named.data.clone())
    };
    let own = find(local);
    let other = find(external);
    let mut data = GraphData::default();
    let counters = |pick: fn(Counters) -> u64| {
        let both = own.iter().chain(&other);
        both.map(|data| pick(data.counters)).fold(0, u64::max)
    };
    let edges = counters(|c| c.edges);
    data.counters = Counters {
        nodes: 0,
        edges,
        frames: 0,
    };
    for side in own.iter().chain(&other) {
        data.counters.nodes = data.counters.nodes.max(side.counters.nodes);
        data.counters.frames = data.counters.frames.max(side.counters.frames);
    }
    let mut unnumbered = Vec::new();
    for (subject, value) in parts {
        match (subject, value) {
            (
                Subject::Node(at, id),
                Value::Node {
                    kind,
                    title,
                    properties,
                    literal,
                },
            ) if *at == graph => {
                let position = match parts.get(&Subject::Layout(graph, *id)) {
                    Some(Value::Layout(position)) => *position,
                    _ => Position::new(0, 0),
                };
                data.nodes.push(NodeRecord {
                    id: *id,
                    kind: *kind,
                    title: title.clone(),
                    position,
                    properties: *properties,
                    literal: literal.clone(),
                });
            }
            (Subject::Input(at, node, pin), Value::Input(source, output)) if *at == graph => {
                let (from, to) = ((*source, *output), (*node, *pin));
                let same = |edge: &&EdgeRecord| edge.from == from && edge.to == to;
                let kept = own.iter().chain(&other);
                let kept = kept.flat_map(|data| &data.edges).find(same);
                match kept {
                    Some(edge) if !data.edges.iter().any(|taken| taken.id == edge.id) => {
                        data.edges.push(*edge);
                    }
                    _ => unnumbered.push((from, to)),
                }
            }
            (Subject::Frame(at, _), Value::Frame(frame)) if *at == graph => {
                data.frames.push(frame.clone());
            }
            _ => {}
        }
    }
    for (from, to) in unnumbered {
        data.counters.edges += 1;
        data.edges.push(EdgeRecord {
            id: data.counters.edges,
            from,
            to,
        });
    }
    data.edges.sort_unstable_by_key(|edge| edge.id);
    let nodes = &data.nodes;
    for frame in &mut data.frames {
        frame
            .members
            .retain(|member| nodes.iter().any(|node| node.id == *member));
    }
    data
}
