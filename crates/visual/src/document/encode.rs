//! Canonical serialization: the same content always yields the same bytes.

mod breakpoint;
mod contents;
mod declaration;
mod deprecated;
mod dialogue;
mod exports;
mod interfaces;
mod query;
mod remote;
mod screens;
mod state_tree;

pub use declaration::declaration_records;
pub(super) use remote::{CALLERS, TRANSFERS};

use super::names::{TARGETS, name, write_kind, write_pin};
use super::values::{quote, write_body, write_typed};
use super::{
    CATALOG_VERSION, DocumentData, FormatError, IMPLIED_COUNTER_SCHEMA, MAX_BYTES, MAX_EDGES,
    MAX_NODES, NamedGraph, Problem, SEMANTIC_SCHEMA, valid_graph_name,
};
use crate::graph::{ImportError, Kind, Literal, Pin};
use crate::semantic::{
    Carries, ClassSort, Dispatch, Port, Scope, Source, Symbols, Unknown, Visibility,
};

/// Append the word of `pin`, as this version or the document calls it.
fn write_end(pin: Pin, kept: &Unknown, out: &mut String) -> bool {
    let Pin::Word(id) = pin else {
        return write_pin(pin, out);
    };
    let word = kept.pin(id);
    out.push_str(word.map_or("", |word| word));
    word.is_some()
}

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
    // Asking for the schema materializes graphs, so it is asked once.
    let schema = document.schema();
    out.word("frameworks-document ").number(schema).line();
    out.word("catalog core ").number(CATALOG_VERSION).line();
    out.word("document ").identity(document.id.number()).line();
    if schema != IMPLIED_COUNTER_SCHEMA {
        out.word("graphs next=").number(document.next_graph).line();
    }
    if schema >= SEMANTIC_SCHEMA {
        out.word("symbols next=")
            .number(document.next_symbol)
            .line();
        out.symbols(&document.symbols);
    }
    for graph in &document.graphs {
        out.graph(graph, &document.symbols.unknown)?;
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

/// Refuse to write, or to adopt, what the decoder would refuse to read.
pub(super) fn admit(document: &DocumentData) -> Result<(), FormatError> {
    let graphs = &document.graphs;
    document.admit_graphs().map_err(|error| {
        whole(match error {
            ImportError::EmptyDocument => Problem::EmptyDocument,
            ImportError::TooManyGraphs => Problem::TooManyGraphs,
            ImportError::DuplicateGraph => Problem::DuplicateGraph,
            ImportError::GraphCounter => Problem::GraphCounter,
            ImportError::GraphName => name_problem(graphs),
            other => Problem::Import(other),
        })
    })?;
    for graph in graphs {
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
        let nominals = document.symbols.nominals();
        data.admit_with(|kind| document.symbols.contract(kind, name_of), &nominals)
            .map_err(|error| {
                whole(match error {
                    ImportError::Connection(_) | ImportError::Cycle(_) => {
                        Problem::Broken(graph.id, error)
                    }
                    other => Problem::Import(other),
                })
            })?;
    }
    document.admit_declarations().map_err(whole)
}

fn name_problem(graphs: &[NamedGraph]) -> Problem {
    if graphs.iter().all(|graph| valid_graph_name(&graph.name)) {
        Problem::NameTaken
    } else {
        Problem::InvalidName
    }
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
        quote(value, &mut self.0);
        self
    }

    fn typed(&mut self, value: &Literal) -> &mut Self {
        self.0.push(' ');
        write_typed(value, &mut self.0);
        self
    }

    fn visibility(&mut self, visibility: Visibility) -> &mut Self {
        match visibility {
            Visibility::Public => self,
            Visibility::Protected => self.word(" protected"),
            Visibility::Private => self.word(" private"),
        }
    }

    fn symbols(&mut self, symbols: &Symbols) {
        if let Some(library) = &symbols.settings.library {
            self.word("library ").text(library).line();
        }
        if symbols.settings.tool {
            self.word("tool").line();
        }
        if symbols.settings.excluded {
            self.word("excluded").line();
        }
        for mark in &symbols.settings.marks {
            self.word("bookmark ").number(mark.graph.number());
            self.word(" ").number(mark.at.x());
            self.word(" ").number(mark.at.y()).word(" ");
            if let Some(node) = mark.node {
                self.number(node).word(" ");
            }
            self.text(&mark.name).line();
        }
        for variable in &symbols.variables {
            self.word("variable ").number(variable.id.number());
            match variable.scope {
                Scope::Member => self.word(" member"),
                Scope::Local(owner) => self.word(" local=").number(owner.number()),
                Scope::Class(owner) => self.word(" class=").number(owner.number()),
            };
            self.access(variable.access);
            self.visibility(variable.visibility).word(" ");
            self.text(&variable.name).typed(&variable.default).line();
            self.export(variable);
        }
        for function in &symbols.functions {
            self.word("function ").number(function.id.number());
            self.word(" graph=").number(function.graph.number());
            if let Some(owner) = function.owner {
                self.word(" owner=").number(owner.number());
            }
            self.visibility(function.visibility);
            self.purity(function.purity).receiver(function.receiver);
            if function.dispatch == Dispatch::Scripts {
                self.word(" scripted");
            }
            if let Some(remote) = &function.remote {
                self.remote(remote);
            }
            if let Some(target) = function.overrides {
                self.word(" overrides=").number(target.number());
            }
            self.line();
            self.ports("input ", &function.inputs);
            self.ports("output ", &function.outputs);
            self.word("end function").line();
        }
        self.deprecations(symbols);
        for structure in &symbols.structures {
            self.word("struct ").number(structure.id.number());
            self.word(" ").text(&structure.name);
            if structure.version > 1 {
                self.word(" version=").number(structure.version);
            }
            self.source(&structure.source).line();
            for (place, field) in structure.fields.iter().enumerate() {
                self.word("field ").port(field);
                self.part(&structure.source, place).line();
            }
            self.word("end struct").line();
        }
        for enumeration in &symbols.enumerations {
            self.word("enum ").number(enumeration.id.number());
            self.word(" ").text(&enumeration.name);
            self.word(" next=").number(enumeration.next);
            self.source(&enumeration.source).line();
            for (place, case) in enumeration.cases.iter().enumerate() {
                self.word("case ").number(case.id.number());
                self.word(" ").number(case.discriminant);
                self.word(" ").text(&case.name);
                self.part(&enumeration.source, place).line();
            }
            self.word("end enum").line();
        }
        for signal in &symbols.signals {
            self.word("signal ").number(signal.id.number());
            self.word(" ").text(&signal.name);
            if let Some(owner) = signal.owner {
                self.word(" owner=").number(owner.number());
            }
            self.visibility(signal.visibility).line();
            self.ports("input ", &signal.parameters);
            self.word("end signal").line();
        }
        for class in &symbols.classes {
            self.word("class ").number(class.id.number());
            self.word(" ").text(&class.name);
            if let Some(base) = class.base {
                self.word(" base=").number(base.number());
            }
            match class.sort {
                ClassSort::Concrete => {}
                ClassSort::Abstract => {
                    self.word(" abstract");
                }
                ClassSort::Interface => {
                    self.word(" interface");
                }
            }
            if class.ability {
                self.word(" ability");
            }
            self.line();
            for held in &class.implements {
                self.word("implements ").number(held.number()).line();
            }
            for (member, value) in &class.defaults {
                self.word("start ").number(member.number());
                self.typed(value).line();
            }
        }
        for import in &symbols.imports {
            self.word("import ").number(import.id.number());
            self.word(" ").text(&import.name);
            match import.origin() {
                Some(origin) => self.origin(origin),
                None => {
                    let document = import.document.number();
                    self.word(" document=").identity(document).word(" library")
                }
            };
            self.interface(import);
        }
        for item in &symbols.macros {
            self.word("macro ").number(item.id.number());
            self.word(" graph=").number(item.graph.number());
            if let Some(parent) = item.parent {
                self.word(" parent=").number(parent.number());
            }
            self.source(&item.source).line();
            let mut place = 0;
            let sides = [("input ", &item.inputs), ("output ", &item.outputs)];
            for (record, tunnels) in sides {
                for tunnel in tunnels {
                    self.word(record).number(tunnel.id.number()).word(" ");
                    self.text(&tunnel.name);
                    match &tunnel.carries {
                        Carries::Execution => self.word(" exec"),
                        Carries::Data(value) => self.typed(value),
                    };
                    self.part(&item.source, place).line();
                    place += 1;
                }
            }
            self.word("end macro").line();
        }
        for content in &symbols.contents {
            self.content(content);
        }
        for native in &symbols.natives {
            self.native(native);
        }
    }

    fn ports(&mut self, record: &str, ports: &[Port]) {
        for port in ports {
            self.word(record).port(port).line();
        }
    }

    fn port(&mut self, port: &Port) -> &mut Self {
        self.number(port.id.number()).word(" ");
        self.text(&port.name).typed(&port.default)
    }

    fn source(&mut self, source: &Source) -> &mut Self {
        match source {
            Source::Here => self,
            Source::Engine => self.word(" native"),
            Source::Elsewhere { origin, .. } => self.origin(*origin),
        }
    }

    /// What the part at `place` is where another document declares it.
    fn part(&mut self, source: &Source, place: usize) -> &mut Self {
        let Source::Elsewhere { parts, .. } = source else {
            return self;
        };
        for part in parts.iter().skip(place).take(1) {
            self.word(" origin=").number(part.number());
        }
        self
    }

    fn graph(&mut self, graph: &NamedGraph, kept: &Unknown) -> Result<(), FormatError> {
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
            if let Kind::Unknown(id) = node.kind {
                self.word(kept.node(id).ok_or(unknown)?).line();
                continue;
            }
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
                let held = node.trigger.as_deref();
                if held.is_some_and(|held| !self.trigger(held)) {
                    return Err(unknown);
                }
            }
            if node.properties.development {
                self.word(" development");
            }
            if let Some(literal) = &node.literal {
                self.word(" value ");
                write_body(literal, &mut self.0);
            }
            for (pin, value) in node.given.iter() {
                self.word(" with ");
                if !write_pin(pin, &mut self.0) {
                    return Err(unknown);
                }
                self.word(" ").typed(value);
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
            let from = write_end(edge.from.1, kept, &mut self.0);
            self.word(" -> ").number(edge.to.0);
            self.word(".");
            if !from || !write_end(edge.to.1, kept, &mut self.0) {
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
