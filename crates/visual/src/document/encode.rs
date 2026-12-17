//! Canonical serialization: the same content always yields the same bytes.

use super::names::{TARGETS, TYPES, name, write_kind, write_pin};
use super::{
    CATALOG_VERSION, DocumentData, FormatError, IMPLIED_COUNTER_SCHEMA, MAX_BYTES, MAX_EDGES,
    MAX_GRAPHS, MAX_NODES, NamedGraph, Problem, SEMANTIC_SCHEMA, same_name, valid_graph_name,
};
use crate::graph::{DataType, ImportError, Literal};
use crate::semantic::{Access, Port, Scope, Symbols};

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
    let schema = document.schema();
    if schema != IMPLIED_COUNTER_SCHEMA {
        out.word("graphs next=").number(document.next_graph).line();
    }
    if schema == SEMANTIC_SCHEMA {
        out.word("symbols next=")
            .number(document.next_symbol)
            .line();
        out.symbols(&document.symbols)?;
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
        for other in graphs.iter().take(index) {
            if other.id == graph.id {
                return Err(whole(Problem::DuplicateGraph));
            }
            if same_name(&other.name, &graph.name) {
                return Err(whole(Problem::NameTaken));
            }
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
        let name_of = |id| {
            let graph = graphs.iter().find(|graph| graph.id == id);
            graph.map(|graph| &*graph.name)
        };
        data.admit_with(|kind| document.symbols.contract(kind, name_of))
            .map_err(|error| whole(Problem::Import(error)))?;
    }
    document.admit_declarations().map_err(whole)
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

    fn literal(&mut self, value: &Literal) -> &mut Self {
        if value.data_type() == DataType::Text {
            self.text(&value.text())
        } else {
            self.word(&value.text())
        }
    }

    fn typed(&mut self, value: &Literal) -> Result<&mut Self, FormatError> {
        let ty = name(&TYPES, value.data_type()).ok_or(whole(Problem::UnknownName))?;
        Ok(self.word(" ").word(ty).word(" ").literal(value))
    }

    fn symbols(&mut self, symbols: &Symbols) -> Result<(), FormatError> {
        for variable in &symbols.variables {
            self.word("variable ").number(variable.id.number());
            match variable.scope {
                Scope::Member => self.word(" member"),
                Scope::Local(owner) => self.word(" local=").number(owner.number()),
            };
            self.word(match variable.access {
                Access::ReadWrite => " mutable ",
                Access::ReadOnly => " readonly ",
            });
            self.text(&variable.name).typed(&variable.default)?.line();
        }
        for function in &symbols.functions {
            self.word("function ").number(function.id.number());
            self.word(" graph=").number(function.graph.number()).line();
            self.ports("input ", &function.inputs)?;
            self.ports("output ", &function.outputs)?;
            self.word("end function").line();
        }
        Ok(())
    }

    fn ports(&mut self, record: &str, ports: &[Port]) -> Result<(), FormatError> {
        for port in ports {
            self.word(record).number(port.id.number()).word(" ");
            self.text(&port.name).typed(&port.default)?.line();
        }
        Ok(())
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
            self.word(" ");
            if !write_kind(node.kind, &mut self.0) {
                return Err(unknown);
            }
            let target = name(&TARGETS, node.properties.target).ok_or(unknown)?;
            self.word(" ").word(target);
            if !node.properties.enabled {
                self.word(" disabled");
            }
            if node.properties.breakpoint {
                self.word(" breakpoint");
            }
            if let Some(literal) = &node.literal {
                self.word(" value ").literal(literal);
            }
            if let Some(title) = &node.title {
                self.word(" ").text(title);
            }
            self.line();
        }
        for edge in &graph.data.edges {
            self.word("edge ").number(edge.id);
            self.word(" ").number(edge.from.0);
            self.word(".");
            let from = write_pin(edge.from.1, &mut self.0);
            self.word(" -> ").number(edge.to.0);
            self.word(".");
            if !from || !write_pin(edge.to.1, &mut self.0) {
                return Err(unknown);
            }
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
