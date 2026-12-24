//! Graphs as a whole, their comment frames, and the changes that start from
//! nodes of one: extraction, expansion and the other forms of a node or a pin.

use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing, refused, refused_graph};
use builder::Json;
use visual::authoring::{Extraction, Impact, Outcome, Refactor, StructureError};
use visual::document::{GraphId, read_kind, read_pin};
use visual::graph::{Endpoint, FrameId, FrameRect, GraphError, MembershipEdit, NodeId, Position};

/// The title of a frame nobody named, as the editor gives it.
const COMMENT: &str = "New comment";

/// That a value is already what is asked refuses nothing.
fn unless_same(done: Result<(), GraphError>) -> Result<(), Refusal> {
    match done {
        Ok(()) | Err(GraphError::NoChange) => Ok(()),
        Err(error) => Err(refused_graph(error)),
    }
}

/// A size of a frame, when it is given.
fn size(params: &mut Params, name: &str) -> Result<Option<u32>, Refusal> {
    let held = params.signed(name)?;
    let size = held.map(u32::try_from).transpose();
    size.map_err(|_| wrong(name, "a whole number that is not negative"))
}

/// What was asked for, or else what is there.
fn asked<T>(given: Option<T>, mut kept: T) -> T {
    if let Some(given) = given {
        kept = given;
    }
    kept
}

fn made(graph: GraphId, outcome: Outcome) -> Made {
    Made {
        graph: Some(asked(outcome.graph, graph)),
        node: outcome.node.map(NodeId::number),
        symbol: outcome.symbol,
        frame: None,
    }
}

impl Batch<'_> {
    pub(super) fn rename_graph(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let name = params.text("name")?;
        params.end()?;
        match self.held.rename_graph(graph, &name) {
            Ok(()) | Err(StructureError::Graph(GraphError::NoChange)) => Ok(Made::default()),
            Err(error) => Err(refused(error)),
        }
    }

    /// The body of a function leaves with its function; a graph with content
    /// is only deleted when that is accepted.
    pub(super) fn delete_graph(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        params.end()?;
        if let Some(function) = self.held.symbols().function_of(graph) {
            let delete = Refactor::DeleteFunction(function.id);
            self.refactor(&delete)?;
            return Ok(Made::default());
        }
        let content = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        let nodes = content.graph().nodes().count();
        let empty = nodes == 0 && content.graph().frames().next().is_none();
        self.held.delete_graph(graph).map_err(refused)?;
        if !empty {
            self.accept(Impact {
                graphs: 1,
                body_nodes: nodes,
                ..Impact::default()
            })?;
        }
        Ok(Made::default())
    }

    /// The nodes a parameter lists, none when it is not given.
    fn members(
        &self,
        graph: GraphId,
        params: &mut Params,
        name: &str,
    ) -> Result<Vec<NodeId>, Refusal> {
        match params.take(name) {
            None => Ok(Vec::new()),
            Some(Json::List(held)) => self.nodes(graph, held),
            Some(_) => Err(wrong(name, "a list of nodes")),
        }
    }

    pub(super) fn add_frame(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let title = params.optional_text("title")?;
        let members = self.members(graph, &mut params, "nodes")?;
        let x = params.signed("x")?;
        let y = params.signed("y")?;
        let width = size(&mut params, "width")?;
        let height = size(&mut params, "height")?;
        params.end()?;
        let position = match (x, y) {
            (Some(x), Some(y)) => Some(Position::new(x, y)),
            (None, None) => None,
            _ => return Err(wrong("x", "given together with `y`")),
        };
        let session = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        // Where it goes and how big it is when the request does not say: as
        // the editor frames a selection.
        let rect = crate::graph::new_frame_rect(session.graph(), &members, position);
        let rect = rect.map_err(refused_graph)?;
        let rect = FrameRect::new(
            asked(position, rect.position()),
            asked(width, rect.width()),
            asked(height, rect.height()),
        );
        let rect = rect.map_err(refused_graph)?;
        let title = asked(title.as_deref(), COMMENT);
        let revision = self.revision(graph)?;
        let editing = self.held.edit(graph);
        let frame = editing.add_frame(revision, title, rect, &members);
        let frame = frame.map_err(refused_graph)?;
        Ok(Made {
            graph: Some(graph),
            frame: Some(frame.number()),
            ..Made::default()
        })
    }

    fn rect_of(&self, graph: GraphId, frame: FrameId) -> Result<FrameRect, Refusal> {
        let session = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        let held = session.graph().frame(frame);
        held.map(|held| held.rect())
            .ok_or_else(|| missing("comment frame"))
    }

    pub(super) fn set_frame(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let frame = self.frame(graph, &mut params)?;
        let title = params.optional_text("title")?;
        let x = params.signed("x")?;
        let y = params.signed("y")?;
        let width = size(&mut params, "width")?;
        let height = size(&mut params, "height")?;
        let attach = self.members(graph, &mut params, "attach")?;
        let detach = self.members(graph, &mut params, "detach")?;
        params.end()?;
        let placed = x.is_some() || y.is_some() || width.is_some() || height.is_some();
        let joined = !attach.is_empty() || !detach.is_empty();
        if title.is_none() && !placed && !joined {
            return Err(wrong("title", "given, or another thing to set"));
        }
        if let Some(title) = title {
            let revision = self.revision(graph)?;
            let editing = self.held.edit(graph);
            unless_same(editing.rename_frame(revision, frame, &title))?;
        }
        if placed {
            let now = self.rect_of(graph, frame)?;
            let position =
                Position::new(asked(x, now.position().x()), asked(y, now.position().y()));
            let width = asked(width, now.width());
            let rect = FrameRect::new(position, width, asked(height, now.height()));
            let rect = rect.map_err(refused_graph)?;
            let revision = self.revision(graph)?;
            let editing = self.held.edit(graph);
            unless_same(editing.layout_frame(revision, frame, rect))?;
        }
        for (members, edit) in [
            (attach, MembershipEdit::Attach),
            (detach, MembershipEdit::Detach),
        ] {
            if !members.is_empty() {
                let revision = self.revision(graph)?;
                let editing = self.held.edit(graph);
                unless_same(editing.edit_frame_members(revision, frame, edit, &members))?;
            }
        }
        Ok(Made::default())
    }

    pub(super) fn remove_frame(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let frame = self.frame(graph, &mut params)?;
        params.end()?;
        let revision = self.revision(graph)?;
        let done = self.held.edit(graph).delete_frame(revision, frame);
        done.map_err(refused_graph)?;
        Ok(Made::default())
    }

    /// Move nodes into a function, a macro or a collapsed graph of their own.
    pub(super) fn extract(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let graph = self.graph_of(&mut params)?;
        let held = params.list("nodes")?;
        let nodes = self.nodes(graph, held)?;
        let into = match params.text("into")?.as_str() {
            "function" => Extraction::Function,
            "macro" => Extraction::Macro,
            "collapsed" => Extraction::Collapse,
            _ => return Err(wrong("into", "function, macro or collapsed")),
        };
        let name = params.optional_text("name")?;
        params.end()?;
        let refactor = Refactor::Extract { graph, nodes, into };
        let outcome = self.refactor(&refactor)?;
        if let (Some(id), Some(name)) = (outcome.symbol, name) {
            self.name_symbol(id, &name)?;
        }
        Ok(made(graph, outcome))
    }

    pub(super) fn expand_node(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        params.end()?;
        let outcome = self.refactor(&Refactor::ExpandNode { graph, node })?;
        Ok(made(graph, outcome))
    }

    pub(super) fn replace_node(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        let word = self.word(&params.text("kind")?)?;
        let kind = read_kind(&word).ok_or_else(|| wrong("kind", "the word of a node kind"))?;
        params.end()?;
        let replace = Refactor::ReplaceNode { graph, node, kind };
        let outcome = self.refactor(&replace)?;
        Ok(made(graph, outcome))
    }

    /// The pin a step is about, and the side of its node it is on.
    fn pin_of(&self, params: &mut Params) -> Result<(GraphId, Endpoint, bool), Refusal> {
        let (graph, node) = self.target(params)?;
        let pin = params.text("pin")?;
        let pin = read_pin(&pin).ok_or_else(|| wrong("pin", "the word of a pin"))?;
        let output = params.flag("output")?;
        let output = output.ok_or_else(|| {
            let why = "The parameter `output` is missing";
            Refusal::new(Code::Malformed, why)
        })?;
        Ok((graph, Endpoint { node, pin }, output))
    }

    pub(super) fn split(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, endpoint, output) = self.pin_of(&mut params)?;
        params.end()?;
        let outcome = self.refactor(&Refactor::Split {
            graph,
            endpoint,
            output,
        })?;
        Ok(made(graph, outcome))
    }

    pub(super) fn recombine(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, node) = self.target(&mut params)?;
        params.end()?;
        self.refactor(&Refactor::Recombine { graph, node })?;
        Ok(Made::default())
    }

    /// Declare a variable for a data pin and connect the two.
    pub(super) fn promote(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let (graph, endpoint, output) = self.pin_of(&mut params)?;
        let name = params.optional_text("name")?;
        params.end()?;
        let outcome = self.refactor(&Refactor::Promote {
            graph,
            endpoint,
            output,
        })?;
        if let (Some(id), Some(name)) = (outcome.symbol, name) {
            self.name_symbol(id, &name)?;
        }
        Ok(made(graph, outcome))
    }
}
