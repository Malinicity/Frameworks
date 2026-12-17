//! Canonical serialization: the same content always yields the same bytes.

use super::names::{KINDS, PINS, TARGETS, name};
use super::{
    CATALOG_VERSION, DocumentData, FormatError, MAX_BYTES, MAX_EDGES, MAX_GRAPHS, MAX_NODES,
    NamedGraph, Problem, SCHEMA_VERSION, valid_graph_name,
};
use crate::graph::ImportError;

pub fn encode(document: &DocumentData) -> Result<String, FormatError> {
    admit(document)?;
    let mut out = Writer(String::new());
    let records: usize = document
        .graphs
        .iter()
        .map(|graph| graph.data.nodes.len() * 2 + graph.data.edges.len() + graph.data.frames.len())
        .sum();
    out.0
        .try_reserve(records.saturating_mul(48).saturating_add(256))
        .map_err(|_| whole(Problem::Exhausted))?;
    out.word("frameworks-document ")
        .number(document.schema())
        .line();
    out.word("catalog core ").number(CATALOG_VERSION).line();
    out.word("document ").identity(document.id.number()).line();
    if document.schema() == SCHEMA_VERSION {
        out.word("graphs next=").number(document.next_graph).line();
    }
    for graph in &document.graphs {
        out.graph(graph)?;
        if out.0.len() > MAX_BYTES {
            return Err(whole(Problem::TooLarge));
        }
    }
    out.word("end document").line();
    if out.0.len() > MAX_BYTES {
        return Err(whole(Problem::TooLarge));
    }
    Ok(out.0)
}

/// Refuse to write what the decoder would refuse to read.
fn admit(document: &DocumentData) -> Result<(), FormatError> {
    let graphs = &document.graphs;
    if graphs.is_empty() {
        return Err(whole(Problem::EmptyDocument));
    }
    if graphs.len() > MAX_GRAPHS {
        return Err(whole(Problem::TooManyGraphs));
    }
    for (index, graph) in graphs.iter().enumerate() {
        if !valid_graph_name(&graph.name) {
            return Err(whole(Problem::InvalidName));
        }
        if graphs.iter().take(index).any(|other| other.id == graph.id) {
            return Err(whole(Problem::DuplicateGraph));
        }
        if graph.id.number() >= document.next_graph {
            return Err(whole(Problem::GraphCounter));
        }
        let data = &graph.data;
        if data.nodes.len() > MAX_NODES
            || data.edges.len() > MAX_EDGES
            || data.frames.len() > MAX_NODES
        {
            return Err(whole(Problem::Import(ImportError::Capacity)));
        }
    }
    Ok(())
}

const fn whole(problem: Problem) -> FormatError {
    FormatError::new(0, problem)
}

struct Writer(String);

impl Writer {
    fn word(&mut self, text: &str) -> &mut Self {
        self.0.push_str(text);
        self
    }

    fn line(&mut self) -> &mut Self {
        self.0.push('\n');
        self
    }

    fn number(&mut self, value: impl ToString) -> &mut Self {
        self.0.push_str(&value.to_string());
        self
    }

    fn identity(&mut self, value: u128) -> &mut Self {
        for shift in (0..32).rev() {
            let digit = ((value >> (shift * 4)) & 0xf) as u32;
            if let Some(digit) = char::from_digit(digit, 16) {
                self.0.push(digit);
            }
        }
        self
    }

    fn text(&mut self, value: &str) -> &mut Self {
        self.0.push('"');
        for character in value.chars() {
            match character {
                '"' => self.0.push_str("\\\""),
                '\\' => self.0.push_str("\\\\"),
                '\n' => self.0.push_str("\\n"),
                '\r' => self.0.push_str("\\r"),
                '\t' => self.0.push_str("\\t"),
                other if other.is_control() => {
                    self.0.push_str("\\u{");
                    for digit in other.escape_unicode().skip(3) {
                        self.0.push(digit);
                    }
                }
                other => self.0.push(other),
            }
        }
        self.0.push('"');
        self
    }

    fn graph(&mut self, graph: &NamedGraph) -> Result<(), FormatError> {
        let unknown = whole(Problem::UnknownName);
        self.word("graph ").number(graph.id.number());
        self.word(" ").text(&graph.name).line();
        let counters = graph.data.counters;
        self.word("counters nodes=").number(counters.nodes);
        self.word(" edges=").number(counters.edges);
        self.word(" frames=").number(counters.frames).line();
        for node in &graph.data.nodes {
            self.word("node ").number(node.id);
            self.word(" ").word(name(&KINDS, node.kind).ok_or(unknown)?);
            let target = name(&TARGETS, node.properties.target).ok_or(unknown)?;
            self.word(" ").word(target);
            if !node.properties.enabled {
                self.word(" disabled");
            }
            if node.properties.breakpoint {
                self.word(" breakpoint");
            }
            if let Some(title) = &node.title {
                self.word(" ").text(title);
            }
            self.line();
        }
        for edge in &graph.data.edges {
            self.word("edge ").number(edge.id);
            self.word(" ").number(edge.from.0);
            self.word(".")
                .word(name(&PINS, edge.from.1).ok_or(unknown)?);
            self.word(" -> ").number(edge.to.0);
            self.word(".").word(name(&PINS, edge.to.1).ok_or(unknown)?);
            self.line();
        }
        self.word("layout").line();
        for node in &graph.data.nodes {
            self.word("place ").number(node.id);
            self.word(" ").number(node.position.x());
            self.word(" ").number(node.position.y()).line();
        }
        for frame in &graph.data.frames {
            let rect = frame.rect;
            self.word("frame ").number(frame.id);
            self.word(" ").number(rect.position().x());
            self.word(" ").number(rect.position().y());
            self.word(" ").number(rect.width());
            self.word(" ").number(rect.height());
            self.word(" ").text(&frame.title);
            for member in &frame.members {
                self.word(" ").number(*member);
            }
            self.line();
        }
        self.word("end graph").line();
        Ok(())
    }
}
