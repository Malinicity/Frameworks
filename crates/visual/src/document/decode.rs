//! Bounded single-pass parsing into a detached candidate.

use super::names::{KINDS, PINS, TARGETS, value};
use super::{
    CATALOG_VERSION, DocumentData, DocumentId, FormatError, GraphId, IMPLIED_COUNTER_SCHEMA,
    MAX_BYTES, MAX_EDGES, MAX_GRAPHS, MAX_LINE, MAX_NODES, NamedGraph, Problem, SCHEMA_VERSION,
    valid_graph_name,
};
use crate::graph::{
    Counters, EdgeRecord, FrameRecord, FrameRect, GraphData, ImportError, NodeRecord, Pin,
    Position, Properties,
};

pub fn decode(text: &str) -> Result<DocumentData, FormatError> {
    if text.len() > MAX_BYTES {
        return Err(FormatError::new(0, Problem::TooLarge));
    }
    let mut lines = Lines {
        rest: text.split('\n'),
        number: 0,
    };
    let schema = header(&mut lines)?;
    let mut line = lines.required()?;
    line.keyword("document")?;
    let id = line.word()?;
    if id.len() != 32 {
        return Err(line.fail(Problem::Malformed));
    }
    let id = u128::from_str_radix(id, 16).map_err(|_| line.fail(Problem::Malformed))?;
    line.finish()?;
    let counter = if schema == SCHEMA_VERSION {
        Some(graph_counter(&mut lines)?)
    } else {
        None
    };
    let mut graphs: Vec<NamedGraph> = Vec::new();
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "graph" => {
                if graphs.len() == MAX_GRAPHS {
                    return Err(line.fail(Problem::TooManyGraphs));
                }
                let graph = graph(line, &mut lines)?;
                if graphs.iter().any(|other| other.id == graph.id) {
                    return Err(FormatError::new(lines.number, Problem::DuplicateGraph));
                }
                reserve(&mut graphs, lines.number)?;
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
        return Err(FormatError::new(lines.number, Problem::EmptyDocument));
    }
    while let Some(line) = lines.next()? {
        if !line.rest.trim().is_empty() {
            return Err(line.fail(Problem::TrailingContent));
        }
    }
    let id = DocumentId::new(id);
    let highest = graphs.iter().map(|graph| graph.id.number()).max();
    let next_graph = match counter {
        Some(next) => next,
        None => highest
            .and_then(|highest| highest.checked_add(1))
            .ok_or(FormatError::new(lines.number, Problem::GraphCounter))?,
    };
    if highest.is_some_and(|highest| highest >= next_graph) {
        return Err(FormatError::new(lines.number, Problem::GraphCounter));
    }
    Ok(DocumentData {
        id,
        next_graph,
        graphs,
    })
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
    let schema: u32 = line.number()?;
    if schema > SCHEMA_VERSION {
        return Err(line.fail(Problem::NewerSchema));
    }
    if schema != SCHEMA_VERSION && schema != IMPLIED_COUNTER_SCHEMA {
        return Err(foreign);
    }
    line.finish()?;
    let mut line = lines.required()?;
    line.keyword("catalog")?;
    line.keyword("core")?;
    let catalog: u32 = line.number()?;
    if catalog > CATALOG_VERSION {
        return Err(line.fail(Problem::NewerCatalog));
    }
    if catalog != CATALOG_VERSION {
        return Err(line.fail(Problem::Malformed));
    }
    line.finish()?;
    Ok(schema)
}

fn graph(mut head: Line<'_>, lines: &mut Lines<'_>) -> Result<NamedGraph, FormatError> {
    let id = GraphId::new(head.number()?);
    let name = head.text()?;
    if !valid_graph_name(&name) {
        return Err(head.fail(Problem::InvalidName));
    }
    head.finish()?;
    let mut data = GraphData {
        counters: counters(lines)?,
        ..GraphData::default()
    };
    let mut placed = 0;
    let mut layout = false;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "node" if !layout && data.edges.is_empty() => {
                admit(&line, data.nodes.len(), MAX_NODES)?;
                let node = node(&mut line)?;
                reserve(&mut data.nodes, line.number)?;
                data.nodes.push(node);
            }
            "edge" if !layout => {
                admit(&line, data.edges.len(), MAX_EDGES)?;
                let edge = edge(&mut line)?;
                reserve(&mut data.edges, line.number)?;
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
                if line.number::<usize>()? != node.id {
                    return Err(line.fail(Problem::MisplacedLayout));
                }
                node.position = Position::new(line.number()?, line.number()?);
                line.finish()?;
                placed += 1;
            }
            "frame" if layout => {
                admit(&line, data.frames.len(), MAX_NODES)?;
                let frame = frame(&mut line)?;
                reserve(&mut data.frames, line.number)?;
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

fn node(line: &mut Line<'_>) -> Result<NodeRecord, FormatError> {
    let id = line.number()?;
    let kind = value(&KINDS, line.word()?).ok_or(line.fail(Problem::UnknownName))?;
    let mut properties = Properties {
        target: value(&TARGETS, line.word()?).ok_or(line.fail(Problem::UnknownName))?,
        ..Properties::default()
    };
    let mut title = None;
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
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
    Ok(NodeRecord {
        id,
        kind,
        title,
        position: Position::new(0, 0),
        properties,
    })
}

fn edge(line: &mut Line<'_>) -> Result<EdgeRecord, FormatError> {
    let id = line.number()?;
    let from = endpoint(line)?;
    line.keyword("->")?;
    let to = endpoint(line)?;
    line.finish()?;
    Ok(EdgeRecord { id, from, to })
}

fn endpoint(line: &mut Line<'_>) -> Result<(usize, Pin), FormatError> {
    let (node, pin) = line
        .word()?
        .split_once('.')
        .ok_or(line.fail(Problem::Malformed))?;
    let node = node.parse().map_err(|_| line.fail(Problem::Malformed))?;
    let pin = value(&PINS, pin).ok_or(line.fail(Problem::UnknownName))?;
    Ok((node, pin))
}

fn frame(line: &mut Line<'_>) -> Result<FrameRecord, FormatError> {
    let id = line.number()?;
    let position = Position::new(line.number()?, line.number()?);
    let rect = FrameRect::new(position, line.number()?, line.number()?)
        .map_err(|error| line.fail(Problem::Import(ImportError::Graph(error))))?;
    let title = line.text()?.into_boxed_str();
    let mut members = Vec::new();
    while !line.is_done() {
        admit(line, members.len(), MAX_NODES)?;
        reserve(&mut members, line.number)?;
        members.push(line.number()?);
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

struct Lines<'a> {
    rest: std::str::Split<'a, char>,
    number: usize,
}

impl<'a> Lines<'a> {
    fn next(&mut self) -> Result<Option<Line<'a>>, FormatError> {
        let Some(text) = self.rest.next() else {
            return Ok(None);
        };
        self.number += 1;
        if text.len() > MAX_LINE {
            return Err(FormatError::new(self.number, Problem::LineTooLong));
        }
        Ok(Some(Line {
            rest: text.strip_suffix('\r').map_or(text, |line| line),
            number: self.number,
        }))
    }

    fn required(&mut self) -> Result<Line<'a>, FormatError> {
        match self.next()? {
            Some(line) if !line.is_done() => Ok(line),
            _ => Err(FormatError::new(self.number, Problem::Truncated)),
        }
    }
}

struct Line<'a> {
    rest: &'a str,
    number: usize,
}

impl<'a> Line<'a> {
    const fn fail(&self, problem: Problem) -> FormatError {
        FormatError::new(self.number, problem)
    }

    fn is_done(&self) -> bool {
        self.rest.trim_start_matches(' ').is_empty()
    }

    fn at_text(&self) -> bool {
        self.rest.trim_start_matches(' ').starts_with('"')
    }

    fn word(&mut self) -> Result<&'a str, FormatError> {
        let text = self.rest.trim_start_matches(' ');
        let (word, rest) = match text.split_once(' ') {
            Some(parts) => parts,
            None => (text, ""),
        };
        if word.is_empty() {
            return Err(self.fail(Problem::Malformed));
        }
        self.rest = rest;
        Ok(word)
    }

    fn keyword(&mut self, expected: &str) -> Result<(), FormatError> {
        if self.word()? == expected {
            Ok(())
        } else {
            Err(self.fail(Problem::Malformed))
        }
    }

    fn number<T: std::str::FromStr>(&mut self) -> Result<T, FormatError> {
        let number = self.number;
        self.word()?
            .parse()
            .map_err(|_| FormatError::new(number, Problem::Malformed))
    }

    fn assignment<T: std::str::FromStr>(&mut self, key: &str) -> Result<T, FormatError> {
        let number = self.number;
        self.word()?
            .strip_prefix(key)
            .and_then(|value| value.parse().ok())
            .ok_or(FormatError::new(number, Problem::Malformed))
    }

    fn text(&mut self) -> Result<String, FormatError> {
        let malformed = self.fail(Problem::Malformed);
        let text = self.rest.trim_start_matches(' ');
        let mut characters = text.strip_prefix('"').ok_or(malformed)?.chars();
        let mut value = String::new();
        loop {
            match characters.next().ok_or(malformed)? {
                '"' => break,
                '\\' => value.push(escape(&mut characters).ok_or(malformed)?),
                other => value.push(other),
            }
        }
        let rest = characters.as_str();
        if !rest.is_empty() && !rest.starts_with(' ') {
            return Err(malformed);
        }
        self.rest = rest;
        Ok(value)
    }

    fn finish(&self) -> Result<(), FormatError> {
        if self.is_done() {
            Ok(())
        } else {
            Err(self.fail(Problem::Malformed))
        }
    }
}

fn escape(characters: &mut std::str::Chars<'_>) -> Option<char> {
    match characters.next()? {
        '"' => Some('"'),
        '\\' => Some('\\'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'u' => {
            if characters.next()? != '{' {
                return None;
            }
            let digits = characters.as_str();
            let end = digits.find('}').filter(|end| (1..=6).contains(end))?;
            let code = u32::from_str_radix(digits.get(..end)?, 16).ok()?;
            for _ in 0..=end {
                characters.next();
            }
            char::from_u32(code)
        }
        _ => None,
    }
}
