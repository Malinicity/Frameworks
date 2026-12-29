//! One function: from its graph to blocks.
//!
//! Execution is followed from the entry. Each node execution reaches becomes
//! one block, found again whenever another path arrives at it, so a join is a
//! block with several predecessors and a loop is an arrival that is reached
//! again. A body that was expanded from a macro is followed through the use,
//! with its own frame, as if its nodes were written in place.

use super::doc::{Doc, View};
use super::family::Family;
use super::frames::{FrameId, Frames};
use super::rest::{RestId, Rests};
use super::shared::Shared;
use super::state::States;
use crate::ir::{Atom, Block, BlockId, Const, Local, LocalId, Moment, Qual, Rvalue, Stmt, Term};
use crate::limits::Bound;
use crate::limits::Budget;
use crate::origin::{Origin, SiteId, Sites};
use crate::readable::Label;
use crate::refusal::{Reason, Refusal, Unsupported};
mod apart;
mod paid;
mod start;

use std::collections::{BTreeMap, BTreeSet};
use visual::document::GraphId;
use visual::graph::{Kind, Node, NodeId, Pin, Service};
use visual::semantic::{Function as Declared, Holding, Purity, Symbols};

/// The inputs of `node` that can be to blame for a fault of it: the object it
/// is done to, a divisor, a number that becomes another and what goes to the
/// engine.
fn blamed<'n>(symbols: &'n Symbols, node: &'n Node) -> impl Iterator<Item = Pin> + 'n {
    let kind = node.kind();
    let mut mentioned = kind.mentions();
    let native = mentioned.any(|id| symbols.native_member(id).is_some());
    let divides = matches!(
        kind,
        Kind::DivideInteger | Kind::Divide | Kind::RemainderInteger | Kind::Remainder
    );
    let turns = matches!(
        kind,
        Kind::Truncate | Kind::Floor | Kind::Ceiling | Kind::Round
    );
    let pins = node.inputs().iter().map(|held| held.pin);
    pins.filter(move |pin| match pin {
        Pin::Target => true,
        Pin::Right => divides,
        Pin::Value => native || turns,
        Pin::Port(_) => native,
        _ => false,
    })
}

/// Where execution arrives: a node of a frame, for the nodes that have
/// several execution inputs that mean different things which one, and what
/// follows when the path ends.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct At {
    pub frame: FrameId,
    pub node: NodeId,
    pub entry: Option<Pin>,
    pub rest: RestId,
}

/// Where the body of a function begins.
#[derive(Clone, Copy)]
pub(super) enum Start {
    Entry,
    /// A handler node and its position among the handlers of the function.
    Handler(NodeId, u32),
    /// An output of a timeline, with its position among the handlers too.
    Moment(NodeId, Pin, Moment, u32),
}

impl Start {
    /// Give it its position among the handlers of the function.
    pub fn count(&mut self, at: u32) {
        match self {
            Self::Entry => {}
            Self::Handler(_, index) | Self::Moment(.., index) => *index = at,
        }
    }
}

pub(super) struct Builder<'a, 'i> {
    pub doc: Doc<'a>,
    pub(super) family: &'i Family<'a>,
    /// The class whose instance the body runs as, which may inherit it.
    pub own: Option<(Qual, Holding)>,
    pub(super) sites: &'i mut Sites,
    pub(super) budget: &'i mut Budget,
    /// The node being lowered or worked out: what a bound is refused at.
    pub(super) at: Option<(FrameId, NodeId)>,
    /// How many arrivals are being lowered one inside the other.
    control: u32,
    pub(super) warnings: &'i mut Vec<SiteId>,
    pub(super) states: &'i mut States,
    /// What the paths that broke off were refused for.
    pub(super) faults: Vec<Refusal>,
    pub(super) rests: Rests,
    /// What is pending where the block being built is.
    pub(super) rest: RestId,
    /// What each loop keeps from one turn to the next.
    pub(super) turns: BTreeMap<(FrameId, NodeId, u8), Atom>,
    /// How many sides that are not certain to run enclose the value being worked out.
    pub(super) guarded: u32,
    pub declared: &'a Declared,
    pub frames: Frames,
    pub(super) views: BTreeMap<GraphId, View<'a>>,
    pub(super) locals: Vec<Local>,
    pub(super) blocks: Vec<Option<Block>>,
    pub(super) arrivals: BTreeMap<At, BlockId>,
    pub(super) end: Option<BlockId>,
    /// Outputs of nodes execution has passed: parameters and call results.
    pub bound: BTreeMap<(FrameId, NodeId, Pin), Atom>,
    /// Outputs of pure nodes already evaluated in the arrival being built.
    pub memo: BTreeMap<(FrameId, NodeId, Pin), Atom>,
    pub cur: Vec<Stmt>,
    /// The block whose statements are being collected in `cur`. A lazy value
    /// closes it and goes on in a later one.
    pub(super) here: BlockId,
    /// The locals that hold what a pin or a variable has, for a debugger.
    pub(super) shown: BTreeSet<(SiteId, Label, LocalId)>,
    /// The arrival being lowered inside the guard of a Debug build.
    pub(super) guarding: Option<At>,
    /// The locals of each function that is being run, by the frame of its body.
    pub variables: BTreeMap<(FrameId, visual::graph::SymbolId), LocalId>,
    /// The first parameter of a method: the instance it runs as.
    pub receiver_local: Option<LocalId>,
    /// Whether the body is a handler, which may wait and has no results.
    pub handler: bool,
    /// The block each wait continues at; a wait names it by position plus one.
    pub resumes: Vec<BlockId>,
    pub(super) inits: Vec<(FrameId, LocalId, Const)>,
    /// How many values are being worked out one inside the other.
    pub(super) depth: u32,
    pub(super) shared: Shared,
}

impl<'a, 'i> Builder<'a, 'i> {
    pub fn new(
        doc: Doc<'a>,
        (family, own): (&'i Family<'a>, Option<(Qual, Holding)>),
        sites: &'i mut Sites,
        budget: &'i mut Budget,
        warnings: &'i mut Vec<SiteId>,
        states: &'i mut States,
        declared: &'a Declared,
    ) -> Self {
        Self {
            doc,
            family,
            own,
            sites,
            budget,
            at: None,
            control: 0,
            warnings,
            states,
            faults: Vec::new(),
            rests: Rests::default(),
            rest: RestId::default(),
            turns: BTreeMap::new(),
            guarded: 0,
            declared,
            frames: Frames::new(declared.graph),
            views: BTreeMap::new(),
            locals: Vec::new(),
            blocks: Vec::new(),
            arrivals: BTreeMap::new(),
            end: None,
            bound: BTreeMap::new(),
            memo: BTreeMap::new(),
            cur: Vec::new(),
            here: BlockId(0),
            guarding: None,
            shown: BTreeSet::new(),
            variables: BTreeMap::new(),
            receiver_local: None,
            handler: false,
            resumes: Vec::new(),
            inits: Vec::new(),
            depth: 0,
            shared: Shared::default(),
        }
    }

    pub fn site(&mut self, frame: FrameId, node: NodeId) -> Result<SiteId, Refusal> {
        let graph = self.frames.get(frame)?.graph;
        let through = self.frames.through(frame)?;
        let origin = Origin::node(self.doc.authoring.id(), graph, node, &through);
        // Checked before the number is made, which would not fit in the table.
        self.paid(self.sites.len() < self.budget.sites, Bound::Sites)?;
        let known = self.sites.len();
        let site = self.sites.intern(origin.clone());
        if self.sites.len() > known {
            let held = self.node(frame, node)?;
            for pin in blamed(self.doc.symbols(), held) {
                self.paid(self.sites.len() < self.budget.sites, Bound::Sites)?;
                self.sites.intern(origin.input(pin));
            }
        }
        Ok(site)
    }

    pub fn declaration_site(&mut self) -> SiteId {
        let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
        self.sites.intern(origin)
    }

    pub fn view(&mut self, frame: FrameId) -> Result<&View<'a>, Refusal> {
        let graph = self.frames.get(frame)?.graph;
        if !self.views.contains_key(&graph) {
            let content = self.doc.graph(graph)?;
            let view = View::new(content);
            let view = view.map_err(|node| self.refuse(frame, node, Unsupported::TurnedOff))?;
            self.views.insert(graph, view);
        }
        self.views
            .get(&graph)
            .ok_or(Refusal::internal("view was not stored"))
    }

    pub fn node(&mut self, frame: FrameId, id: NodeId) -> Result<&'a Node, Refusal> {
        let graph = self.view(frame)?.graph;
        graph
            .node(id)
            .ok_or(Refusal::internal("connection to a node that is gone"))
    }

    /// Say a debugger that `local` holds what `pin` of the node gave.
    pub(super) fn show(
        &mut self,
        frame: FrameId,
        node: NodeId,
        pin: Pin,
        local: LocalId,
    ) -> Result<(), Refusal> {
        let site = self.site(frame, node)?;
        self.shown.insert((site, Label::Output(pin), local));
        Ok(())
    }

    pub fn refuse(&mut self, frame: FrameId, node: NodeId, why: Unsupported) -> Refusal {
        let graph = match self.frames.get(frame) {
            Ok(found) => found.graph,
            Err(refusal) => return refusal,
        };
        let through = match self.frames.through(frame) {
            Ok(chain) => chain,
            Err(refusal) => return refusal,
        };
        let origin = Origin::node(self.doc.authoring.id(), graph, node, &through);
        Refusal::at(Reason::Unsupported(why), origin)
    }

    pub fn emit(&mut self, stmt: Stmt) -> Result<(), Refusal> {
        let paid = self.budget.statements.take(1);
        self.paid(paid, Bound::Statements)?;
        self.cur.push(stmt);
        Ok(())
    }

    /// An atom holding `value`. Scalars are inline, the rest get a local.
    pub fn constant(&mut self, value: Const, site: SiteId) -> Result<Atom, Refusal> {
        Ok(match value {
            Const::Int(held) => Atom::Int(held),
            Const::Float(held) => Atom::Float(held),
            Const::Bool(held) => Atom::Bool(held),
            other => {
                let dst = self.temp(other.ty())?;
                self.emit(Stmt::Assign {
                    dst,
                    value: Rvalue::Const(other),
                    site,
                })?;
                Atom::Local(dst)
            }
        })
    }

    pub fn end_block(&mut self) -> Result<BlockId, Refusal> {
        if let Some(block) = self.end {
            return Ok(block);
        }
        if !self.handler && !self.declared.outputs.is_empty() {
            return Err(Refusal::internal(
                "execution ends in a function with results",
            ));
        }
        let site = self.declaration_site();
        let id = self.reserve()?;
        self.fill(
            id,
            Block {
                stmts: Vec::new(),
                term: Term::Return(Vec::new()),
                site,
            },
        )?;
        self.end = Some(id);
        Ok(id)
    }

    pub(super) fn reserve(&mut self) -> Result<BlockId, Refusal> {
        let paid = self.budget.blocks.take(1);
        self.paid(paid, Bound::Blocks)?;
        self.blocks.push(None);
        Ok(BlockId(crate::origin::number(self.blocks.len() - 1)))
    }

    pub(super) fn fill(&mut self, id: BlockId, block: Block) -> Result<(), Refusal> {
        let index =
            usize::try_from(id.0).map_err(|_| Refusal::new(Reason::TooLarge(Bound::Blocks)))?;
        let slot = self.blocks.get_mut(index);
        *slot.ok_or(Refusal::internal("block was never reserved"))? = Some(block);
        Ok(())
    }

    /// The block for execution arriving at `at`, built on first arrival.
    pub fn arrive(&mut self, at: At) -> Result<BlockId, Refusal> {
        // An arrival already built closes a cycle and nests nothing.
        if let Some(found) = self.arrivals.get(&at) {
            return Ok(*found);
        }
        let outer = self.at.replace((at.frame, at.node));
        let answer = if self.control < self.budget.control {
            self.control += 1;
            let answer = self.arrive_fresh(at);
            self.control -= 1;
            answer
        } else {
            Err(self.too_large(Bound::Chain))
        };
        self.at = outer;
        answer
    }

    fn arrive_fresh(&mut self, at: At) -> Result<BlockId, Refusal> {
        let id = self.reserve()?;
        self.arrivals.insert(at, id);
        self.build(at, id)
    }

    /// Go through the node of `at` in a Debug build, and straight to what
    /// follows it in a Release one. One that waits cannot be passed over
    /// without changing what comes after.
    pub(super) fn only_in_debug(
        &mut self,
        at: At,
        kind: Kind,
        out: Option<Pin>,
    ) -> Result<Term, Refusal> {
        let waits = match kind {
            Kind::Delay | Kind::Await(_) | Kind::Timeline(_) => true,
            Kind::Call(callee) => self.doc.symbols().waits(callee),
            Kind::Service(service @ Service::Ability(_), _) => service.waits(),
            _ => false,
        };
        let Some(out) = out.filter(|_| !waits) else {
            return Err(self.refuse(at.frame, at.node, Unsupported::TurnedOff));
        };
        let inside = self.reserve()?;
        let outer = self.guarding.replace(at);
        let built = self.build(at, inside);
        self.guarding = outer;
        Ok(Term::Branch {
            condition: Atom::Development,
            then: built?,
            otherwise: self.follow(at.frame, at.node, out)?,
        })
    }

    /// Lower the node of `at` into the block `id`.
    fn build(&mut self, at: At, id: BlockId) -> Result<BlockId, Refusal> {
        let outer = std::mem::take(&mut self.cur);
        let outer_memo = std::mem::take(&mut self.memo);
        let outer_shared = std::mem::take(&mut self.shared);
        let outer_here = std::mem::replace(&mut self.here, id);
        let outer_rest = std::mem::replace(&mut self.rest, at.rest);
        let term = self.protect(at).and_then(|()| self.node_term(at));
        let tail = std::mem::replace(&mut self.here, outer_here);
        let stmts = std::mem::replace(&mut self.cur, outer);
        self.memo = outer_memo;
        self.rest = outer_rest;
        let site = self.site(at.frame, at.node);
        let filled = term.and_then(|term| {
            let site = site?;
            self.fill(tail, Block { stmts, term, site })?;
            self.empty_cells(id, site)
        });
        self.shared = outer_shared;
        filled?;
        Ok(id)
    }

    /// The block that execution leaving `node` through `out` arrives at.
    pub fn follow(&mut self, frame: FrameId, node: NodeId, out: Pin) -> Result<BlockId, Refusal> {
        self.apart(|builder| builder.followed(frame, node, out))
    }

    fn followed(&mut self, frame: FrameId, node: NodeId, out: Pin) -> Result<BlockId, Refusal> {
        let target = self.view(frame)?.next.get(&(node, out)).copied();
        let Some((next, pin)) = target else {
            return self.finish();
        };
        let kind = self.node(frame, next)?.kind();
        if matches!(kind, Kind::Flow(_) | Kind::Service(..)) {
            let at = self.approach(frame, next, kind.returns(), pin)?;
            return self.arrive(at);
        }
        let entry =
            matches!(kind, Kind::Expand(_) | Kind::Outputs(_) | Kind::Timeline(_)).then_some(pin);
        self.arrive(At {
            frame,
            node: next,
            entry,
            rest: self.rest,
        })
    }

    pub(super) fn goto(&mut self, frame: FrameId, node: NodeId, out: Pin) -> Result<Term, Refusal> {
        Ok(Term::Goto(self.follow(frame, node, out)?))
    }

    /// The local of a variable that the function `frame` is a part of declares.
    pub fn variable(
        &self,
        frame: FrameId,
        id: visual::graph::SymbolId,
    ) -> Result<LocalId, Refusal> {
        let mut at = Some(frame);
        while let Some(frame) = at {
            if let Some(found) = self.variables.get(&(frame, id)) {
                return Ok(*found);
            }
            at = self.frames.get(frame)?.parent.map(|(outer, _)| outer);
        }
        Err(Refusal::internal("variable of another owner"))
    }

    pub fn calls_pure(&self, callee: visual::graph::SymbolId) -> bool {
        self.doc.symbols().purity(callee) == Some(Purity::Pure)
    }
}
