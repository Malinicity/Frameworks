//! The edits of one request, done one after another on the document in memory.
//! What a step makes can be named `as` something, and a later one refers to it
//! as `@something`.

use super::super::access::Workspace;
use super::super::contract::{Code, DocumentStamp, Refusal};
use super::super::params::{Params, wrong};
use crate::studio::offers::Offers;
use builder::Json;
use visual::authoring::uses::{Names, Renamed};
use visual::authoring::{Authoring, Impact, Outcome, Plan, Refactor, StructureError};
use visual::document::GraphId;
use visual::graph::{FrameId, GraphError, NodeId, SymbolId};
use visual::semantic::SymbolError;

/// The identities one step made.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Made {
    pub(super) graph: Option<GraphId>,
    pub(super) node: Option<usize>,
    pub(super) symbol: Option<SymbolId>,
    pub(super) frame: Option<usize>,
}

impl Made {
    const fn anything(self) -> bool {
        self.graph.is_some() || self.node.is_some() || self.symbol.is_some() || self.frame.is_some()
    }
}

pub(super) struct Step {
    pub(super) edit: usize,
    pub(super) label: Option<String>,
    pub(super) made: Made,
}

pub(super) struct Batch<'a> {
    pub(super) held: Authoring,
    /// The project and the file of the document, for what takes from others.
    pub(super) workspace: &'a Workspace,
    pub(super) home: &'a DocumentStamp,
    /// Whether what takes something away may be done.
    confirmed: bool,
    pub(super) made: Vec<Step>,
    /// What the steps took away besides what they asked for.
    pub(super) impact: Impact,
    /// The stored catalog, read by the first step that adds from it.
    pub(super) offers: Option<Offers>,
    /// What each step gave another name, in their order.
    pub(super) renamed: Vec<Vec<Renamed>>,
    /// Whether a step gave the document whole.
    pub(super) restored: bool,
    /// The edits that take back the steps that have short ones, in their order.
    pub(super) inverse: Vec<Json>,
    /// Whether a step has none, so that only the whole document takes it back.
    pub(super) whole: bool,
}

pub(super) fn refused_graph(error: GraphError) -> Refusal {
    let code = match error {
        GraphError::MissingNode | GraphError::MissingFrame => Code::NotFound,
        _ => Code::EditRefused,
    };
    Refusal::new(code, error.message())
}

pub(in crate::api) fn refused(error: StructureError) -> Refusal {
    match error {
        StructureError::Graph(error) => refused_graph(error),
        StructureError::MissingSymbol => Refusal::new(Code::NotFound, error.message()),
        other => Refusal::new(Code::EditRefused, other.message()),
    }
}

pub(super) fn missing(what: &str) -> Refusal {
    let message = ["The document has no such ", what].concat();
    Refusal::new(Code::NotFound, message)
}

fn add(sum: &mut Impact, more: Impact) {
    sum.nodes += more.nodes;
    sum.links += more.links;
    sum.graphs += more.graphs;
    sum.body_nodes += more.body_nodes;
    sum.locals += more.locals;
    sum.values += more.values;
    sum.members += more.members;
    sum.overrides += more.overrides;
    sum.types += more.types;
    sum.emptied += more.emptied;
}

impl<'a> Batch<'a> {
    pub(super) fn new(
        held: Authoring,
        confirmed: bool,
        workspace: &'a Workspace,
        home: &'a DocumentStamp,
    ) -> Self {
        Self {
            held,
            workspace,
            home,
            confirmed,
            made: Vec::new(),
            impact: Impact::default(),
            offers: None,
            renamed: Vec::new(),
            restored: false,
            inverse: Vec::new(),
            whole: false,
        }
    }

    /// Do the edit `held` states, which is the `index`th of its request.
    pub(super) fn apply(&mut self, index: usize, held: Json) -> Result<(), Refusal> {
        let at = |name: &str, why: Refusal| {
            let place = ["edit ", &index.to_string(), name, ": ", &why.message].concat();
            Refusal::new(why.code, place)
        };
        let mut params = Params::within("edits", held).map_err(|why| at("", why))?;
        let op = params.text("op").map_err(|why| at("", why))?;
        let named = [" (", &op, ")"].concat();
        let label = params.optional_text("as").map_err(|why| at(&named, why))?;
        let before = Names::of(&self.held);
        let short = self.inverse.len();
        let made = self.step(&op, params).map_err(|why| at(&named, why))?;
        self.whole |= self.inverse.len() == short;
        let renamed = before.renamed(&Names::of(&self.held));
        if !renamed.is_empty() {
            self.renamed.push(renamed);
        }
        let created = made.anything();
        if label.is_some() && !created {
            let why = Refusal::new(Code::Malformed, "The step makes nothing to name");
            return Err(at(&named, why));
        }
        if let Some(name) = &label
            && self.labeled(name).is_some()
        {
            let why = Refusal::new(Code::Malformed, "The name is given twice");
            return Err(at(&named, why));
        }
        if created {
            self.made.push(Step {
                edit: index,
                label,
                made,
            });
        }
        Ok(())
    }

    fn step(&mut self, op: &str, params: Params) -> Result<Made, Refusal> {
        match op {
            "create_graph" => self.create_graph(params),
            "add_node" => self.add_node(params),
            "move_node" => self.move_node(params),
            "remove_node" => self.remove_node(params),
            "set_node" => self.set_node(params),
            "set_input" => self.set_input(params),
            "connect" => self.connect(params),
            "disconnect" => self.disconnect(params),
            "add_symbol" => self.add_symbol(params),
            "rename" => self.rename(params),
            "remove_symbol" => self.remove_symbol(params),
            "restore" => self.restore(params),
            "set_symbol" => self.set_symbol(params),
            "set_signature" => self.set_signature(params),
            "set_row_link" => self.set_row_link(params),
            "implement" => self.implement(params),
            "set_override" => self.set_override(params),
            "set_start" => self.set_start(params),
            "set_export" => self.set_export(params),
            "duplicate" => self.duplicate(params),
            "set_content" => self.set_content(params),
            "remove_state" => self.remove_state(params),
            "remove_tree_variable" => self.remove_tree_variable(params),
            "add_row" => self.add_row(params),
            "set_row" => self.set_row(params),
            "set_cell" => self.set_cell(params),
            "remove_row" => self.remove_row(params),
            "add_widget" => self.add_widget(params),
            "set_widget" => self.set_widget(params),
            "remove_widget" => self.remove_widget(params),
            "configure" => self.configure(params),
            "rename_graph" => self.rename_graph(params),
            "delete_graph" => self.delete_graph(params),
            "add_frame" => self.add_frame(params),
            "set_frame" => self.set_frame(params),
            "remove_frame" => self.remove_frame(params),
            "extract" => self.extract(params),
            "expand_node" => self.expand_node(params),
            "replace_node" => self.replace_node(params),
            "split" => self.split(params),
            "recombine" => self.recombine(params),
            "promote" => self.promote(params),
            "import" => self.import(params),
            "update_import" => self.update_import(params),
            "update_members" => self.update_members(params),
            _ => Err(Refusal::new(Code::Malformed, "There is no such edit")),
        }
    }

    fn labeled(&self, name: &str) -> Option<Made> {
        let mut made = self.made.iter();
        let found = made.find(|step| step.label.as_deref() == Some(name));
        found.map(|step| step.made)
    }

    /// An identity given as a number, or as the `@name` of what made it.
    fn identity(
        &self,
        name: &str,
        held: Json,
        of: fn(Made) -> Option<u64>,
    ) -> Result<u64, Refusal> {
        if let Some(label) = held.text().and_then(|held| held.strip_prefix('@')) {
            let found = self.labeled(label).and_then(of);
            return found.ok_or_else(|| wrong(name, "a name an earlier edit gave to one"));
        }
        let number = held.whole().and_then(|held| u64::try_from(held).ok());
        number.ok_or_else(|| wrong(name, "a number or the name an earlier edit gave"))
    }

    pub(super) fn graph_of(&self, params: &mut Params) -> Result<GraphId, Refusal> {
        let held = params.given("graph")?;
        self.graph_named(held)
    }

    /// The graph of the document that a number or an `@name` is.
    pub(super) fn graph_named(&self, held: Json) -> Result<GraphId, Refusal> {
        let of = |made: Made| made.graph.map(|held| u64::from(held.number()));
        let number = self.identity("graph", held, of)?;
        let number = u32::try_from(number).map_err(|_| missing("graph"))?;
        let graph = GraphId::new(number);
        self.held.session(graph).ok_or_else(|| missing("graph"))?;
        Ok(graph)
    }

    pub(super) fn node_number(&self, params: &mut Params) -> Result<usize, Refusal> {
        let held = params.given("node")?;
        let of = |made: Made| made.node.map(|held| held as u64);
        let number = self.identity("node", held, of)?;
        usize::try_from(number).map_err(|_| missing("node"))
    }

    pub(super) fn symbol_in(&self, name: &str, held: Json) -> Result<SymbolId, Refusal> {
        let of = |made: Made| made.symbol.map(|held| u64::from(held.number()));
        let number = self.identity(name, held, of)?;
        let number = u32::try_from(number).map_err(|_| missing("declaration"))?;
        Ok(SymbolId::new(number))
    }

    /// The word of a kind or a type, with every `@name` in it replaced by the
    /// declaration it made.
    pub(super) fn word(&self, held: &str) -> Result<String, Refusal> {
        let mut out = String::new();
        let mut rest = held;
        while let Some((head, tail)) = rest.split_once('@') {
            let (name, after) = match tail.split_once(':') {
                Some((name, after)) => (name, Some(after)),
                None => (tail, None),
            };
            let symbol = self.labeled(name).and_then(|made| made.symbol);
            let symbol =
                symbol.ok_or_else(|| wrong("kind or type", "of names that earlier edits gave"))?;
            out.push_str(head);
            out.push_str(&symbol.number().to_string());
            match after {
                Some(after) => {
                    out.push(':');
                    rest = after;
                }
                None => rest = "",
            }
        }
        out.push_str(rest);
        Ok(out)
    }

    /// Refuse to take something away unless that was accepted.
    pub(super) fn accept(&mut self, impact: Impact) -> Result<(), Refusal> {
        if impact.is_destructive() && !self.confirmed {
            let why = "This takes content away. A dry run says what; \"confirm\": true accepts it";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
        add(&mut self.impact, impact);
        Ok(())
    }

    fn commit(&mut self, plan: Plan) -> Result<Outcome, Refusal> {
        self.accept(plan.impact())?;
        self.held.commit(plan).map_err(refused)
    }

    /// Plan and commit one of the document's refactors. One that takes
    /// something away is only committed when that was accepted.
    pub(super) fn refactor(&mut self, refactor: &Refactor) -> Result<Outcome, Refusal> {
        let plan = self.held.plan(refactor);
        let plan = plan.map_err(|error| self.refused_for(refactor, error))?;
        self.commit(plan)
    }

    /// A refusal of `refactor`, which says what repeats a name when that is why.
    pub(super) fn refused_for(&self, refactor: &Refactor, error: StructureError) -> Refusal {
        let mut refusal = refused(error);
        if let StructureError::Symbol(SymbolError::NameTaken | SymbolError::InvalidName) = error
            && let Some(about) = self.held.refused_over(refactor)
        {
            refusal.message.extend([" (", &about, ")"]);
        }
        refusal
    }

    /// The same, of a value that is given: that it is already so refuses
    /// nothing, as in the editor.
    pub(super) fn settle(&mut self, refactor: &Refactor) -> Result<(), Refusal> {
        match self.held.plan(refactor) {
            Ok(plan) => self.commit(plan).map(drop),
            Err(StructureError::Graph(GraphError::NoChange)) => Ok(()),
            Err(error) => Err(self.refused_for(refactor, error)),
        }
    }

    /// A list of nodes, each a number or the name of what made it.
    pub(super) fn nodes(&self, graph: GraphId, held: Vec<Json>) -> Result<Vec<NodeId>, Refusal> {
        let session = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        let of = |made: Made| made.node.map(|held| held as u64);
        let found = held.into_iter().map(|held| {
            let number = self.identity("nodes", held, of)?;
            let mut nodes = session.graph().nodes().map(|node| node.id());
            let found = nodes.find(|id| id.number() as u64 == number);
            found.ok_or_else(|| missing("node"))
        });
        found.collect()
    }

    /// A declaration that is named, or `null` for none.
    pub(super) fn reference(&self, name: &str, held: Json) -> Result<Option<SymbolId>, Refusal> {
        match held {
            Json::Null => Ok(None),
            held => self.symbol_in(name, held).map(Some),
        }
    }

    /// The frame of `graph` that is given as `frame`.
    pub(super) fn frame(&self, graph: GraphId, params: &mut Params) -> Result<FrameId, Refusal> {
        let held = params.given("frame")?;
        let of = |made: Made| made.frame.map(|held| held as u64);
        let number = self.identity("frame", held, of)?;
        let session = self.held.session(graph).ok_or_else(|| missing("graph"))?;
        let mut frames = session.graph().frames().map(|frame| frame.id());
        let found = frames.find(|id| id.number() as u64 == number);
        found.ok_or_else(|| missing("comment frame"))
    }
}
