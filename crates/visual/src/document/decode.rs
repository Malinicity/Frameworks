//! Bounded single-pass parsing into a detached candidate.

mod classes;
mod contents;
mod deprecated;
mod dialogue;
mod exports;
mod interfaces;
mod lines;
mod natives;
mod remote;
mod settings;
mod state_tree;
mod symbols;

pub(in crate::document) use lines::{Line, Lines};

use super::names::{KINDS, TARGETS, kind, pin, value};
use super::values::{read_body, read_typed};
use super::{
    CATALOG_VERSION, Dialect, DocumentData, DocumentId, FormatError, GraphId,
    IMPLIED_COUNTER_SCHEMA, MAX_BYTES, MAX_EDGES, MAX_GRAPHS, MAX_NODES, NamedGraph, Problem,
    SCHEMA_VERSION, TRADE_SCHEMA, connections, same_name, valid_graph_name,
};
use crate::graph::{
    Counters, EdgeRecord, FrameRecord, FrameRect, Given, GraphData, ImportError, Kind, MAX_PORTS,
    NodeRecord, Pin, Position, Properties,
};
use crate::semantic::{Keeper, MAX_UNKNOWN, Symbols};
use std::collections::BTreeMap;

pub fn decode(text: &str) -> Result<DocumentData, FormatError> {
    let document = parse(text)?;
    document
        .admit_declarations()
        .map_err(|problem| FormatError::new(0, problem))?;
    connections::admit(&document, text)?;
    Ok(document)
}

/// The document as its records state it, before its declarations are admitted.
pub(super) fn parse(text: &str) -> Result<DocumentData, FormatError> {
    if text.len() > MAX_BYTES {
        return Err(FormatError::new(0, Problem::TooLarge));
    }
    let mut lines = Lines::over(text);
    let schema = header(&mut lines)?;
    let dialect = Dialect(schema);
    let mut line = lines.required()?;
    line.keyword("document")?;
    let id = line.word()?;
    if id.len() != 32 {
        return Err(line.fail(Problem::Malformed));
    }
    let id = u128::from_str_radix(id, 16).map_err(|_| line.fail(Problem::Malformed))?;
    line.finish()?;
    let counter = if schema == IMPLIED_COUNTER_SCHEMA {
        None
    } else {
        Some(graph_counter(&mut lines)?)
    };
    let next_symbol = if dialect.semantic() {
        symbols::counter(&mut lines)?
    } else {
        0
    };
    let mut declared = Symbols::default();
    let mut graphs: Vec<NamedGraph> = Vec::new();
    let mut keeper = Keeper::default();
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            word @ ("variable" | "function" | "struct" | "enum" | "signal" | "class" | "start"
            | "implements" | "import" | "macro" | "native" | "table" | "timeline"
            | "dialogue" | "statetree")
                if dialect.semantic() && graphs.is_empty() =>
            {
                symbols::declaration(word, line, &mut lines, &mut declared, dialect)?;
            }
            "deprecated" if dialect.deprecations() && graphs.is_empty() => {
                deprecated::read(line, &mut declared)?;
            }
            "export" if dialect.engine() && graphs.is_empty() => {
                exports::export(line, &mut declared)?;
            }
            word @ ("library" | "tool" | "excluded" | "bookmark")
                if dialect.engine() && graphs.is_empty() && declared.is_empty() =>
            {
                settings::setting(word, line, &mut declared.settings)?;
            }
            "graph" => {
                if graphs.len() == MAX_GRAPHS {
                    return Err(line.fail(Problem::TooManyGraphs));
                }
                let graph = graph(line, &mut lines, dialect, &mut keeper)?;
                for other in &graphs {
                    if other.id == graph.id {
                        return Err(FormatError::new(lines.number(), Problem::DuplicateGraph));
                    }
                    if same_name(&other.name, &graph.name) {
                        return Err(FormatError::new(lines.number(), Problem::NameTaken));
                    }
                }
                reserve(&mut graphs, lines.number())?;
                graphs.push(graph);
            }
            "end" => {
                line.keyword("document")?;
                line.finish()?;
                break;
            }
            _ => return Err(line.fail(Problem::UnknownRecord)),
        }
    }
    if graphs.is_empty() {
        return Err(FormatError::new(lines.number(), Problem::EmptyDocument));
    }
    while let Some(line) = lines.next()? {
        if !line.rest().trim().is_empty() {
            return Err(line.fail(Problem::TrailingContent));
        }
    }
    let id = DocumentId::new(id);
    let highest = graphs.iter().map(|graph| graph.id.number()).max();
    let next_graph = match counter {
        Some(next) => next,
        None => highest
            .and_then(|highest| highest.checked_add(1))
            .ok_or(FormatError::new(lines.number(), Problem::GraphCounter))?,
    };
    if highest.is_some_and(|highest| highest >= next_graph) {
        return Err(FormatError::new(lines.number(), Problem::GraphCounter));
    }
    declared.unknown = keeper.finish();
    let document = DocumentData {
        id,
        next_graph,
        next_symbol,
        symbols: declared,
        graphs,
    };
    if schema < TRADE_SCHEMA && document.uses_trade() {
        return Err(FormatError::new(lines.number(), Problem::UnknownRecord));
    }
    Ok(document)
}

fn graph_counter(lines: &mut Lines<'_>) -> Result<u32, FormatError> {
    let mut line = lines.required()?;
    let next = match line.word()? {
        "graphs" => line
            .word()?
            .strip_prefix("next=")
            .and_then(|n| n.parse().ok()),
        _ => None,
    };
    let next = next.ok_or(line.fail(Problem::GraphCounter))?;
    line.finish()?;
    Ok(next)
}

fn header(lines: &mut Lines<'_>) -> Result<u32, FormatError> {
    let foreign = FormatError::new(1, Problem::NotADocument);
    let mut line = lines.next()?.ok_or(foreign)?;
    if line.word().map_err(|_| foreign)? != "frameworks-document" {
        return Err(foreign);
    }
    let schema: u32 = line.parse()?;
    if schema > SCHEMA_VERSION {
        return Err(line.fail(Problem::NewerSchema));
    }
    if schema < IMPLIED_COUNTER_SCHEMA {
        return Err(foreign);
    }
    line.finish()?;
    let mut line = lines.required()?;
    line.keyword("catalog")?;
    line.keyword("core")?;
    let catalog: u32 = line.parse()?;
    if catalog > CATALOG_VERSION {
        return Err(line.fail(Problem::NewerCatalog));
    }
    if catalog != CATALOG_VERSION {
        return Err(line.fail(Problem::Malformed));
    }
    line.finish()?;
    Ok(schema)
}

fn graph(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    dialect: Dialect,
    keeper: &mut Keeper,
) -> Result<NamedGraph, FormatError> {
    let id = GraphId::new(head.parse()?);
    let name = head.text()?;
    if !valid_graph_name(&name) {
        return Err(head.fail(Problem::InvalidName));
    }
    head.finish()?;
    let mut data = GraphData {
        counters: counters(lines)?,
        ..GraphData::default()
    };
    // Bytes each node this version does not know takes so far.
    let mut unknown: BTreeMap<usize, usize> = BTreeMap::new();
    let mut placed = 0;
    let mut layout = false;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "node" if !layout && data.edges.is_empty() => {
                admit(&line, data.nodes.len(), MAX_NODES)?;
                let taken = line.clone();
                let node = match node(&mut line, dialect) {
                    Err(error) if error.problem == Problem::UnknownName && dialect.keeps() => {
                        kept(taken, keeper, &mut unknown)?
                    }
                    other => other?,
                };
                reserve(&mut data.nodes, line.number())?;
                data.nodes.push(node);
            }
            "edge" if !layout => {
                admit(&line, data.edges.len(), MAX_EDGES)?;
                let edge = edge(&mut line, dialect, keeper, &mut unknown)?;
                reserve(&mut data.edges, line.number())?;
                data.edges.push(edge);
            }
            "layout" if !layout => {
                line.finish()?;
                layout = true;
            }
            "place" if layout && data.frames.is_empty() => {
                let node = data
                    .nodes
                    .get_mut(placed)
                    .ok_or(line.fail(Problem::MisplacedLayout))?;
                if line.parse::<usize>()? != node.id {
                    return Err(line.fail(Problem::MisplacedLayout));
                }
                node.position = Position::new(line.parse()?, line.parse()?);
                line.finish()?;
                placed += 1;
            }
            "frame" if layout => {
                admit(&line, data.frames.len(), MAX_NODES)?;
                let frame = frame(&mut line)?;
                reserve(&mut data.frames, line.number())?;
                data.frames.push(frame);
            }
            "end" => {
                line.keyword("graph")?;
                line.finish()?;
                if !layout || placed != data.nodes.len() {
                    return Err(line.fail(Problem::MisplacedLayout));
                }
                return Ok(NamedGraph {
                    id,
                    name: name.into_boxed_str(),
                    data,
                });
            }
            "node" | "edge" | "layout" | "place" | "frame" => {
                return Err(line.fail(Problem::MisplacedLayout));
            }
            _ => return Err(line.fail(Problem::UnknownRecord)),
        }
    }
}

fn counters(lines: &mut Lines<'_>) -> Result<Counters, FormatError> {
    let mut line = lines.required()?;
    line.keyword("counters")?;
    let counters = Counters {
        nodes: line.assignment("nodes=")?,
        edges: line.assignment("edges=")?,
        frames: line.assignment("frames=")?,
    };
    line.finish()?;
    if counters.nodes > MAX_NODES || counters.frames > MAX_NODES {
        return Err(line.fail(Problem::Import(ImportError::Capacity)));
    }
    Ok(counters)
}

fn node(line: &mut Line<'_>, dialect: Dialect) -> Result<NodeRecord, FormatError> {
    let id = line.parse()?;
    let word = line.word()?;
    let named = if dialect.semantic() {
        kind(word, dialect)
    } else {
        value(&KINDS, word)
    };
    let kind = named.ok_or(line.fail(Problem::UnknownName))?;
    let mut properties = Properties {
        target: value(&TARGETS, line.word()?).ok_or(line.fail(Problem::UnknownName))?,
        ..Properties::default()
    };
    let mut title = None;
    let mut literal = None;
    let mut given = Vec::new();
    while !line.is_done() {
        if line.at_text() {
            title = Some(line.text()?.into_boxed_str());
            line.finish()?;
            break;
        }
        match line.word()? {
            "disabled" if properties.enabled && !properties.breakpoint => {
                properties.enabled = false;
            }
            "breakpoint" if !properties.breakpoint => properties.breakpoint = true,
            "development" if dialect.development() && !properties.development => {
                properties.development = true;
            }
            "value" if literal.is_none() => {
                let Kind::Literal(ty) = kind else {
                    return Err(line.fail(Problem::Malformed));
                };
                literal = Some(read_body(line, ty, dialect)?);
            }
            "with" if dialect.keeps() && given.len() < MAX_PORTS => {
                let word = line.word()?;
                let pin = self::pin(word).ok_or(line.fail(Problem::UnknownName))?;
                given.push((pin, read_typed(line, dialect)?));
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
    let given = Given::new(given).ok_or(line.fail(Problem::Malformed))?;
    if matches!(kind, Kind::Literal(_)) != literal.is_some() {
        return Err(line.fail(Problem::Malformed));
    }
    Ok(NodeRecord {
        id,
        kind,
        title,
        position: Position::new(0, 0),
        properties,
        literal,
        given,
    })
}

/// A node whose kind, pin or type this version does not know, as it is
/// written. Its size is checked before anything of it is kept.
fn kept(
    mut line: Line<'_>,
    keeper: &mut Keeper,
    unknown: &mut BTreeMap<usize, usize>,
) -> Result<NodeRecord, FormatError> {
    let id = line.parse()?;
    let text = line.rest();
    if text.len() > MAX_UNKNOWN {
        return Err(line.fail(Problem::UnknownTooLarge));
    }
    unknown.insert(id, text.len());
    let record = keeper.node(text).ok_or(line.fail(Problem::Exhausted))?;
    Ok(NodeRecord {
        id,
        kind: Kind::Unknown(record),
        title: None,
        position: Position::new(0, 0),
        properties: Properties::default(),
        literal: None,
        given: Given::default(),
    })
}

fn edge(
    line: &mut Line<'_>,
    dialect: Dialect,
    keeper: &mut Keeper,
    unknown: &mut BTreeMap<usize, usize>,
) -> Result<EdgeRecord, FormatError> {
    let id = line.parse()?;
    let from = endpoint(line, dialect, keeper, unknown)?;
    line.keyword("->")?;
    let to = endpoint(line, dialect, keeper, unknown)?;
    line.finish()?;
    Ok(EdgeRecord { id, from, to })
}

fn endpoint(
    line: &mut Line<'_>,
    dialect: Dialect,
    keeper: &mut Keeper,
    unknown: &mut BTreeMap<usize, usize>,
) -> Result<(usize, Pin), FormatError> {
    let (node, pin) = line
        .word()?
        .split_once('.')
        .ok_or(line.fail(Problem::Malformed))?;
    let node = node.parse().map_err(|_| line.fail(Problem::Malformed))?;
    let word = pin;
    let pin = self::pin(word).filter(|pin| match pin {
        Pin::Port(_) => dialect.semantic(),
        Pin::Target => dialect.addresses(),
        _ => true,
    });
    if let Some(pin) = pin {
        return Ok((node, pin));
    }
    let taken = unknown.get_mut(&node);
    let taken = taken.ok_or(line.fail(Problem::UnknownName))?;
    *taken = taken.saturating_add(word.len());
    if *taken > MAX_UNKNOWN {
        return Err(line.fail(Problem::UnknownTooLarge));
    }
    let id = keeper.pin(word).ok_or(line.fail(Problem::Exhausted))?;
    Ok((node, Pin::Word(id)))
}

fn frame(line: &mut Line<'_>) -> Result<FrameRecord, FormatError> {
    let id = line.parse()?;
    let position = Position::new(line.parse()?, line.parse()?);
    let rect = FrameRect::new(position, line.parse()?, line.parse()?)
        .map_err(|error| line.fail(Problem::Import(ImportError::Graph(error))))?;
    let title = line.text()?.into_boxed_str();
    let mut members = Vec::new();
    while !line.is_done() {
        admit(line, members.len(), MAX_NODES)?;
        reserve(&mut members, line.number())?;
        members.push(line.parse()?);
    }
    Ok(FrameRecord {
        id,
        title,
        rect,
        members,
    })
}

fn admit(line: &Line<'_>, count: usize, limit: usize) -> Result<(), FormatError> {
    if count < limit {
        Ok(())
    } else {
        Err(line.fail(Problem::Import(ImportError::Capacity)))
    }
}

fn reserve<T>(items: &mut Vec<T>, line: usize) -> Result<(), FormatError> {
    items
        .try_reserve(1)
        .map_err(|_| FormatError::new(line, Problem::Exhausted))
}
