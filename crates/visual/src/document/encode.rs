//! Canonical serialization: the same content always yields the same bytes.

use super::names::{TARGETS, name, write_kind, write_pin};
use super::values::{quote, write_body, write_typed};
use super::{
    CATALOG_VERSION, DocumentData, FormatError, IMPLIED_COUNTER_SCHEMA, MAX_BYTES, MAX_EDGES,
    MAX_NODES, NamedGraph, Problem, SEMANTIC_SCHEMA, valid_graph_name,
};
use crate::graph::{ImportError, Literal};
use crate::semantic::{
    Access, Carries, Import, Origin, Port, Purity, Scope, Shape, Symbols, TakenPort, Visibility,
};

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
    if schema >= SEMANTIC_SCHEMA {
        out.word("symbols next=")
            .number(document.next_symbol)
            .line();
        out.symbols(&document.symbols);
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
            .map_err(|error| whole(Problem::Import(error)))?;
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

    fn origin(&mut self, origin: Origin) -> &mut Self {
        self.word(" document=").identity(origin.document.number());
        self.word(" symbol=").number(origin.symbol.number())
    }

    /// Ends the record of `import`, with what was taken of its class.
    fn interface(&mut self, import: &Import) {
        if import.lineage.is_empty() && import.members.is_empty() && import.withheld.is_empty() {
            self.line();
            return;
        }
        self.word(" taken").line();
        for origin in &import.lineage {
            self.word("ancestor").origin(*origin).line();
        }
        for name in &import.withheld {
            self.word("withheld ").text(name).line();
        }
        for member in &import.members {
            let word = match member.shape {
                Shape::Variable { .. } => "variable",
                Shape::Function { .. } => "function",
                Shape::Signal { .. } => "signal",
            };
            self.word(word).word(" ").number(member.id.number());
            self.origin(member.origin);
            if let Shape::Variable { access, .. } = member.shape {
                self.word(match access {
                    Access::ReadWrite => " mutable",
                    Access::ReadOnly => " readonly",
                });
            }
            self.visibility(member.visibility);
            if let Shape::Function { purity, .. } = member.shape {
                self.purity(purity);
            }
            self.word(" ").text(&member.name);
            match &member.shape {
                Shape::Variable { default, .. } => {
                    self.typed(default).line();
                    continue;
                }
                Shape::Function {
                    inputs, outputs, ..
                } => {
                    self.line();
                    self.taken_ports("input ", inputs);
                    self.taken_ports("output ", outputs);
                }
                Shape::Signal { parameters } => {
                    self.line();
                    self.taken_ports("input ", parameters);
                }
            }
            self.word("end ").word(word).line();
        }
        self.word("end import").line();
    }

    fn taken_ports(&mut self, word: &str, ports: &[TakenPort]) {
        for taken in ports {
            self.word(word).number(taken.origin.number());
            self.word(" ").number(taken.port.id.number());
            self.word(" ").text(&taken.port.name);
            self.typed(&taken.port.default).line();
        }
    }

    fn purity(&mut self, purity: Purity) -> &mut Self {
        match purity {
            Purity::Impure => self,
            Purity::Pure => self.word(" pure"),
        }
    }

    fn symbols(&mut self, symbols: &Symbols) {
        for variable in &symbols.variables {
            self.word("variable ").number(variable.id.number());
            match variable.scope {
                Scope::Member => self.word(" member"),
                Scope::Local(owner) => self.word(" local=").number(owner.number()),
                Scope::Class(owner) => self.word(" class=").number(owner.number()),
            };
            self.word(match variable.access {
                Access::ReadWrite => " mutable",
                Access::ReadOnly => " readonly",
            });
            self.visibility(variable.visibility).word(" ");
            self.text(&variable.name).typed(&variable.default).line();
        }
        for function in &symbols.functions {
            self.word("function ").number(function.id.number());
            self.word(" graph=").number(function.graph.number());
            if let Some(owner) = function.owner {
                self.word(" owner=").number(owner.number());
            }
            self.visibility(function.visibility);
            self.purity(function.purity);
            if let Some(target) = function.overrides {
                self.word(" overrides=").number(target.number());
            }
            self.line();
            self.ports("input ", &function.inputs);
            self.ports("output ", &function.outputs);
            self.word("end function").line();
        }
        for structure in &symbols.structures {
            self.word("struct ").number(structure.id.number());
            self.word(" ").text(&structure.name).line();
            self.ports("field ", &structure.fields);
            self.word("end struct").line();
        }
        for enumeration in &symbols.enumerations {
            self.word("enum ").number(enumeration.id.number());
            self.word(" ").text(&enumeration.name);
            self.word(" next=").number(enumeration.next).line();
            for case in &enumeration.cases {
                self.word("case ").number(case.id.number());
                self.word(" ").number(case.discriminant);
                self.word(" ").text(&case.name).line();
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
            self.line();
        }
        for import in &symbols.imports {
            self.word("import ").number(import.id.number());
            self.word(" ").text(&import.name);
            self.origin(Origin {
                document: import.document,
                symbol: import.symbol,
            });
            self.interface(import);
        }
        for item in &symbols.macros {
            self.word("macro ").number(item.id.number());
            self.word(" graph=").number(item.graph.number());
            if let Some(parent) = item.parent {
                self.word(" parent=").number(parent.number());
            }
            self.line();
            let sides = [("input ", &item.inputs), ("output ", &item.outputs)];
            for (record, tunnels) in sides {
                for tunnel in tunnels {
                    self.word(record).number(tunnel.id.number()).word(" ");
                    self.text(&tunnel.name);
                    match &tunnel.carries {
                        Carries::Execution => self.word(" exec"),
                        Carries::Data(value) => self.typed(value),
                    };
                    self.line();
                }
            }
            self.word("end macro").line();
        }
    }

    fn ports(&mut self, record: &str, ports: &[Port]) {
        for port in ports {
            self.word(record).number(port.id.number()).word(" ");
            self.text(&port.name).typed(&port.default).line();
        }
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
                self.word(" value ");
                write_body(literal, &mut self.0);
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
