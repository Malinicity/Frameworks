//! A document taken apart into the things that can change independently, each
//! addressed by identity, and put back together.
//!
//! Where a node stands is a separate subject from what the node is, so moving
//! it and renaming it are independent. A connection is addressed by the pin
//! that owns it: data by the input it arrives at, so two producers for one
//! input are the same subject, and execution by the output it leaves, so two
//! destinations for one output are and two predecessors of one input are not.

use super::MergeError;
use crate::document::{DocumentData, GraphId, NamedGraph};
use crate::graph::{
    Contract, Counters, EdgeRecord, FrameRecord, Given, GraphData, Kind, Literal, NodeRecord, Pin,
    Position, Properties, SymbolId, Trigger, ValueType,
};
use crate::semantic::{
    Class, Content, Enumeration, Function, Import, Macro, Native, Settings, Signal, Structure,
    Symbols, Variable,
};
use std::collections::BTreeMap;

/// What a difference is about.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Subject {
    /// What the document states about itself.
    Settings,
    Declaration(SymbolId),
    Graph(GraphId),
    Node(GraphId, usize),
    Layout(GraphId, usize),
    /// The connection arriving at one input of one node.
    Input(GraphId, usize, Pin),
    /// The connection leaving one execution output of one node.
    Output(GraphId, usize, Pin),
    Frame(GraphId, usize),
}

impl Subject {
    pub const fn graph(self) -> Option<GraphId> {
        match self {
            Self::Settings | Self::Declaration(_) => None,
            Self::Graph(graph)
            | Self::Node(graph, _)
            | Self::Layout(graph, _)
            | Self::Input(graph, _, _)
            | Self::Output(graph, _, _)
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
    Content(Content),
    Native(Native),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Value {
    Settings(Settings),
    Declaration(Declared),
    Graph(Box<str>),
    Node {
        kind: Kind,
        title: Option<Box<str>>,
        properties: Properties,
        trigger: Option<Box<Trigger>>,
        literal: Option<Literal>,
        given: Given,
    },
    Layout(Position),
    Input(usize, Pin),
    Output(usize, Pin),
    Frame(FrameRecord),
}

pub(super) type Parts = BTreeMap<Subject, Value>;

/// Whether `edge` of `graph` is a step of execution.
fn is_execution(data: &DocumentData, graph: &GraphData, edge: &EdgeRecord) -> bool {
    let name_of = |id: GraphId| {
        let found = data.graphs.iter().find(|named| named.id == id);
        found.map(|named| &*named.name)
    };
    let typed = |(node, pin): (usize, Pin), output: bool| {
        let index = graph.nodes.binary_search_by_key(&node, |record| record.id);
        let kind = graph.nodes.get(index.ok()?)?.kind;
        let of = |contract: &Contract| {
            let spec = if output {
                contract.output(pin)
            } else {
                contract.input(pin)
            };
            spec.map(|spec| spec.ty)
        };
        if kind.is_resolved() {
            of(&*data.symbols.contract(kind, name_of)?)
        } else {
            of(kind.contract())
        }
    };
    match typed(edge.from, true).or_else(|| typed(edge.to, false)) {
        // A missing declaration leaves only the shape as evidence: several
        // connections into one input can only be execution.
        Some(ValueType::Unknown) | None => {
            let arriving = graph.edges.iter().filter(|other| other.to == edge.to);
            arriving.count() > 1
        }
        Some(ty) => ty == ValueType::Execution,
    }
}

pub(super) fn take_apart(data: &DocumentData) -> Parts {
    let mut parts = Parts::new();
    let symbols = &data.symbols;
    let settings = Value::Settings(symbols.settings.clone());
    parts.insert(Subject::Settings, settings);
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
    for item in &symbols.contents {
        declare(item.id, Declared::Content(item.clone()));
    }
    for item in &symbols.natives {
        declare(item.id, Declared::Native(item.clone()));
    }
    for named in &data.graphs {
        let graph = named.id;
        parts.insert(Subject::Graph(graph), Value::Graph(named.name.clone()));
        for node in &named.data.nodes {
            let value = Value::Node {
                kind: node.kind,
                title: node.title.clone(),
                properties: node.properties,
                trigger: node.trigger.clone(),
                literal: node.literal.clone(),
                given: node.given.clone(),
            };
            parts.insert(Subject::Node(graph, node.id), value);
            let layout = Value::Layout(node.position);
            parts.insert(Subject::Layout(graph, node.id), layout);
        }
        for edge in &named.data.edges {
            let ((source, output), (target, input)) = (edge.from, edge.to);
            if is_execution(data, &named.data, edge) {
                let at = Subject::Output(graph, source, output);
                parts.insert(at, Value::Output(target, input));
            } else {
                let at = Subject::Input(graph, target, input);
                parts.insert(at, Value::Input(source, output));
            }
        }
        for frame in &named.data.frames {
            let value = Value::Frame(frame.clone());
            parts.insert(Subject::Frame(graph, frame.id), value);
        }
    }
    parts
}

/// The output and the input a connection subject joins.
pub(super) fn ends(subject: Subject, value: &Value) -> Option<((usize, Pin), (usize, Pin))> {
    match (subject, value) {
        (Subject::Input(_, target, input), Value::Input(source, output)) => {
            Some(((*source, *output), (target, input)))
        }
        (Subject::Output(_, source, output), Value::Output(target, input)) => {
            Some(((source, output), (*target, *input)))
        }
        _ => None,
    }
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
        Declared::Content(item) => symbols.contents.push(item),
        Declared::Native(item) => symbols.natives.push(item),
    }
}

/// The declarations and settings among `values`.
pub(super) fn declared<'a>(values: impl Iterator<Item = &'a Value>) -> Symbols {
    let mut symbols = Symbols::default();
    for value in values {
        match value {
            Value::Declaration(held) => declare(&mut symbols, held),
            Value::Settings(settings) => symbols.settings = settings.clone(),
            _ => {}
        }
    }
    symbols
}

/// The document `parts` describe. Graphs keep the order of `local`, followed
/// by those only `external` has; a connection keeps the identity it had.
pub(super) fn put_together(
    parts: &Parts,
    local: &DocumentData,
    external: &DocumentData,
) -> Result<DocumentData, MergeError> {
    // Subjects are ordered by identity, so every declaration list comes out
    // in the ascending order a document requires.
    let mut merged = DocumentData {
        id: local.id,
        next_graph: local.next_graph.max(external.next_graph),
        next_symbol: local.next_symbol.max(external.next_symbol),
        symbols: declared(parts.values()),
        graphs: Vec::new(),
    };
    // Both sides hold the same records of what is not known.
    merged.symbols.unknown.clone_from(&local.symbols.unknown);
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
            data: graph_data(parts, source.id, local, external)?,
        });
    }
    Ok(merged)
}

fn graph_data(
    parts: &Parts,
    graph: GraphId,
    local: &DocumentData,
    external: &DocumentData,
) -> Result<GraphData, MergeError> {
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
                    trigger,
                    literal,
                    given,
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
                    trigger: trigger.clone(),
                    literal: literal.clone(),
                    given: given.clone(),
                });
            }
            (
                Subject::Input(at, ..) | Subject::Output(at, ..),
                Value::Input(..) | Value::Output(..),
            ) if *at == graph => {
                let Some((from, to)) = ends(*subject, value) else {
                    continue;
                };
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
        let next = data.counters.edges.checked_add(1);
        data.counters.edges = next.ok_or(MergeError::Exhausted)?;
        data.edges.push(EdgeRecord {
            id: data.counters.edges,
            from,
            to,
        });
    }
    data.edges.sort_unstable_by_key(|edge| edge.id);
    Ok(data)
}
