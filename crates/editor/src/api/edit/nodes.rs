//! The edits of graphs: nodes, their values and their connections.

use super::super::catalog::PREFIX;
use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing, refused, refused_graph};
use super::symbols::literal;
use crate::studio::node_palette::plain;
use builder::Json;
use visual::authoring::replacements;
use visual::document::{GraphId, kind_word, read_kind, read_pin};
use visual::graph::{DisconnectScope, Edit, Endpoint, Kind, Node, NodeId, Pin, Position, Revision};
use visual::semantic::{Passing, Shape, Unknown};

/// Refuse a kind that the editor's Palette adds to no graph, saying why. What
/// one graph does not admit of the others is refused by the document.
fn addable(word: &str, kind: Kind) -> Result<(), Refusal> {
    let why = match kind {
        Kind::Entry(_) => String::from("a function graph is made with its entry node"),
        Kind::Unknown(_) => String::from("this version does not know it"),
        old if Kind::ALL.contains(&old) && !plain().any(|held| held == old) => {
            let none = Unknown::default();
            let instead = replacements(old).iter();
            let instead: Vec<String> = instead.filter_map(|held| kind_word(*held, &none)).collect();
            let mut why =
                String::from("it has no lowering and is only read so that old documents open. ");
            if instead.is_empty() {
                why.push_str("Declare your own variables, functions and signals");
            } else {
                why.push_str("Use one of: ");
                why.push_str(&instead.join(", "));
            }
            why
        }
        _ => return Ok(()),
    };
    let message = ["`", word, "` cannot be added: ", &why].concat();
    Err(Refusal::new(Code::EditRefused, message))
}

impl Batch<'_> {
    pub(super) fn create_graph(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let name = params.text("name")?;
        params.end()?;
        let graph = self.held.create_graph(&name).map_err(refused)?;
        Ok(Made {
            graph: Some(graph),
            ..Made::default()
        })
    }

    fn node_in(&self, graph: GraphId, number: usize) -> Result<&Node, Refusal> {
        let session = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        let mut nodes = session.graph().nodes();
        let found = nodes.find(|node| node.id().number() == number);
        found.ok_or_else(|| missing("node"))
    }

    /// The graph and the node a step is about.
    pub(super) fn target(&self, params: &mut Params) -> Result<(GraphId, NodeId), Refusal> {
        let graph = self.graph_of(params)?;
        let number = self.node_number(params)?;
        Ok((graph, self.node_in(graph, number)?.id()))
    }

    pub(super) fn revision(&self, graph: GraphId) -> Result<Revision, Refusal> {
        let session = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        Ok(session.revision())
    }

    fn change(&mut self, graph: GraphId, edit: Edit) -> Result<(), Refusal> {
        let revision = self.revision(graph)?;
        let done = self.held.edit(graph).apply(revision, edit);
        done.map(drop).map_err(refused_graph)
    }

    /// How to give a type to the pin at `end`, when it is one that the engine
    /// leaves without a type and the document therefore states one for.
    fn open_pin(&self, graph: GraphId, end: Endpoint) -> Option<String> {
        let Kind::Call(id) = self.node_in(graph, end.node.number()).ok()?.kind() else {
            return None;
        };
        let (native, member) = self.held.symbols().native_member(id)?;
        let Shape::Function {
            inputs, outputs, ..
        } = &member.shape
        else {
            return None;
        };
        let held = inputs.iter().chain(outputs).find(|held| {
            let loose = matches!(held.passing, Passing::Variant | Passing::Untyped);
            loose && end.pin == Pin::Port(held.port.id)
        })?;
        let symbol = id.number().to_string();
        let said = [
            " (the engine gives `",
            &held.port.name,
            "` of ",
            &native.name,
            ".",
            &member.name,
            " no type, so this document states one: set_signature on symbol ",
            &symbol,
            ")",
        ];
        Some(said.concat())
    }

    /// [`Self::change`], whose refusal tells of a pin that has no type yet.
    fn typed(&mut self, graph: GraphId, edit: Edit, ends: &[Endpoint]) -> Result<(), Refusal> {
        self.change(graph, edit).map_err(|mut why| {
            let hint = ends.iter().find_map(|end| self.open_pin(graph, *end));
            why.message.extend(hint);
            why
        })
    }

    pub(super) fn add_node(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let asked = params.text("kind")?;
        let x = params.signed_or("x", 0)?;
        let y = params.signed_or("y", 0)?;
        let class = params.take("class");
        // The names of the engine hold `@`, so its words are not rewritten.
        if asked.starts_with(PREFIX) {
            let class = class.map(|held| self.symbol_in("class", held));
            let class = class.transpose()?;
            params.end()?;
            return self.add_member(graph, &asked, class, Position::new(x, y));
        }
        if class.is_some() {
            return Err(wrong("class", "left out unless `kind` is of the catalog"));
        }
        let word = self.word(&asked)?;
        let kind = read_kind(&word).ok_or_else(|| wrong("kind", "the word of a node kind"))?;
        params.end()?;
        addable(&word, kind)?;
        let placed = self.held.place(graph, kind, Position::new(x, y));
        let node = placed.map_err(refused_graph)?;
        let node = node.ok_or_else(|| Refusal::new(Code::EditRefused, "No node was placed"))?;
        Ok(Made {
            graph: Some(graph),
            node: Some(node.number()),
            ..Made::default()
        })
    }

    pub(super) fn move_node(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        let x = params.signed("x")?;
        let y = params.signed("y")?;
        params.end()?;
        let (Some(x), Some(y)) = (x, y) else {
            return Err(wrong("x", "given together with `y`"));
        };
        let revision = self.revision(graph)?;
        let moves = Vec::from([(node, Position::new(x, y))]);
        let done = self.held.edit(graph).move_nodes(revision, moves);
        done.map_err(refused_graph)?;
        Ok(Made::default())
    }

    pub(super) fn remove_node(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        params.end()?;
        let revision = self.revision(graph)?;
        let done = self.held.edit(graph).delete_nodes(revision, &[node]);
        done.map_err(refused_graph)?;
        Ok(Made::default())
    }

    /// The title, the value of a constant and the marks of one node.
    pub(super) fn set_node(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        let title = params.optional_text("title")?;
        let value = params.optional_text("value")?;
        let value = value.as_deref().map(literal).transpose()?;
        let enabled = params.flag("enabled")?;
        let breakpoint = params.flag("breakpoint")?;
        let development = params.flag("development")?;
        params.end()?;
        let marked = enabled.is_some() || breakpoint.is_some() || development.is_some();
        if title.is_none() && value.is_none() && !marked {
            return Err(wrong("title", "given, or another thing to set"));
        }
        if let Some(title) = title {
            self.change(graph, Edit::Rename(node, title))?;
        }
        if let Some(value) = value {
            self.change(graph, Edit::Literal(node, value))?;
        }
        if marked {
            let mut wanted = self.node_in(graph, node.number())?.properties();
            if let Some(enabled) = enabled {
                wanted.enabled = enabled;
            }
            if let Some(breakpoint) = breakpoint {
                wanted.breakpoint = breakpoint;
            }
            if let Some(development) = development {
                wanted.development = development;
            }
            self.change(graph, Edit::Properties(node, wanted))?;
        }
        Ok(Made::default())
    }

    /// What an input takes while nothing is connected to it; `null` leaves it
    /// to its declaration.
    pub(super) fn set_input(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        let pin = params.text("pin")?;
        let pin = read_pin(&pin).ok_or_else(|| wrong("pin", "the word of a pin"))?;
        let value = match params.given("value")? {
            Json::Null => None,
            Json::Text(held) => Some(literal(&held)?),
            _ => return Err(wrong("value", "text such as \"f64 10\", or null")),
        };
        params.end()?;
        let end = Endpoint { node, pin };
        self.typed(graph, Edit::Give(end, value), &[end])?;
        Ok(Made::default())
    }

    /// One end of a connection, `{"node":...,"pin":...}`.
    fn end_of(&self, graph: GraphId, name: &str, held: Json) -> Result<Endpoint, Refusal> {
        let mut params = Params::within(name, held)?;
        let number = self.node_number(&mut params)?;
        let pin = params.text("pin")?;
        params.end()?;
        let pin = read_pin(&pin).ok_or_else(|| wrong("pin", "the word of a pin"))?;
        let node = self.node_in(graph, number)?.id();
        Ok(Endpoint { node, pin })
    }

    pub(super) fn connect(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let from = self.end_of(graph, "from", params.given("from")?)?;
        let to = self.end_of(graph, "to", params.given("to")?)?;
        params.end()?;
        self.typed(graph, Edit::Connect(from, to), &[to, from])?;
        Ok(Made::default())
    }

    /// Both ends name one connection; one end alone names all of its pin.
    pub(super) fn disconnect(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let from = params.take("from");
        let from = from.map(|held| self.end_of(graph, "from", held));
        let from = from.transpose()?;
        let to = params.take("to");
        let to = to.map(|held| self.end_of(graph, "to", held)).transpose()?;
        params.end()?;
        let edit = match (from, to) {
            (Some(from), Some(to)) => Edit::Unlink(from, to),
            (Some(from), None) => Edit::DisconnectAll(DisconnectScope::Output(from)),
            (None, Some(to)) => Edit::DisconnectAll(DisconnectScope::Input(to)),
            (None, None) => return Err(wrong("from", "given, or `to`")),
        };
        self.change(graph, edit)?;
        Ok(Made::default())
    }
}
