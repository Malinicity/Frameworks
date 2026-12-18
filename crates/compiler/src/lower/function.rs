//! One function: from its graph to blocks.
//!
//! Execution is followed from the entry. Each node execution reaches becomes
//! one block, found again whenever another path arrives at it, so a join is a
//! block with several predecessors and a loop is an arrival that is reached
//! again. A body that was expanded from a macro is followed through the use,
//! with its own frame, as if its nodes were written in place.

use super::doc::{Doc, View};
use super::frames::{FrameId, Frames};
use super::shared::Shared;
use crate::ir::{Atom, Awaited, Block, BlockId, Const, Local, LocalId, Rvalue, Stmt, Term};
use crate::limits::Budget;
use crate::origin::{Origin, SiteId, Sites};
use crate::refusal::{Reason, Refusal, Unsupported};
mod paid;
mod start;

use std::collections::BTreeMap;
use visual::document::GraphId;
use visual::graph::{Kind, Node, NodeId, Pin};
use visual::semantic::{Function as Declared, Purity};

/// Where execution arrives: a node of a frame, and for the nodes that have
/// several execution inputs that mean different things, which one.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct At {
    pub frame: FrameId,
    pub node: NodeId,
    pub entry: Option<Pin>,
}

/// Where the body of a function begins.
#[derive(Clone, Copy)]
pub(super) enum Start {
    Entry,
    /// A handler node and its position among the handlers of the function.
    Handler(NodeId, u32),
}

pub(super) struct Builder<'a, 'i> {
    pub doc: Doc<'a>,
    pub(super) sites: &'i mut Sites,
    pub(super) budget: &'i mut Budget,
    /// The node being lowered or worked out: what a bound is refused at.
    pub(super) at: Option<(FrameId, NodeId)>,
    /// How many arrivals are being lowered one inside the other.
    control: u32,
    pub(super) warnings: &'i mut Vec<SiteId>,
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
    pub variables: BTreeMap<visual::graph::SymbolId, LocalId>,
    /// The first parameter of a method: the instance it runs as.
    pub receiver_local: Option<LocalId>,
    /// Whether the body is a handler, which may wait and has no results.
    pub handler: bool,
    /// The block each wait continues at; a wait names it by position plus one.
    pub resumes: Vec<BlockId>,
    pub(super) inits: Vec<(LocalId, Const)>,
    /// How many values are being worked out one inside the other.
    pub(super) depth: u32,
    pub(super) shared: Shared,
}

impl<'a, 'i> Builder<'a, 'i> {
    pub fn new(
        doc: Doc<'a>,
        sites: &'i mut Sites,
        budget: &'i mut Budget,
        warnings: &'i mut Vec<SiteId>,
        declared: &'a Declared,
    ) -> Self {
        Self {
            doc,
            sites,
            budget,
            at: None,
            control: 0,
            warnings,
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
        self.paid(self.sites.len() < self.budget.sites)?;
        Ok(self.sites.intern(origin))
    }

    pub fn declaration_site(&mut self) -> SiteId {
        let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
        self.sites.intern(origin)
    }

    pub fn view(&mut self, frame: FrameId) -> Result<&View<'a>, Refusal> {
        let graph = self.frames.get(frame)?.graph;
        if !self.views.contains_key(&graph) {
            let content = self.doc.graph(graph)?;
            self.views.insert(graph, View::new(content));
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
        self.paid(paid)?;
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
        self.paid(paid)?;
        self.blocks.push(None);
        Ok(BlockId(crate::origin::number(self.blocks.len() - 1)))
    }

    pub(super) fn fill(&mut self, id: BlockId, block: Block) -> Result<(), Refusal> {
        let index = usize::try_from(id.0).map_err(|_| Refusal::new(Reason::TooLarge))?;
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
            Err(self.too_large())
        };
        self.at = outer;
        answer
    }

    fn arrive_fresh(&mut self, at: At) -> Result<BlockId, Refusal> {
        let id = self.reserve()?;
        self.arrivals.insert(at, id);
        let outer = std::mem::take(&mut self.cur);
        let outer_memo = std::mem::take(&mut self.memo);
        let outer_shared = std::mem::take(&mut self.shared);
        let outer_here = std::mem::replace(&mut self.here, id);
        let term = self.protect(at).and_then(|()| self.node_term(at));
        let tail = std::mem::replace(&mut self.here, outer_here);
        let stmts = std::mem::replace(&mut self.cur, outer);
        self.memo = outer_memo;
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
        let target = self.view(frame)?.next.get(&(node, out)).copied();
        let Some((next, pin)) = target else {
            return self.end_block();
        };
        let kind = self.node(frame, next)?.kind();
        let entry = matches!(kind, Kind::Expand(_) | Kind::Outputs(_)).then_some(pin);
        self.arrive(At {
            frame,
            node: next,
            entry,
        })
    }

    pub(super) fn goto(&mut self, frame: FrameId, node: NodeId, out: Pin) -> Result<Term, Refusal> {
        Ok(Term::Goto(self.follow(frame, node, out)?))
    }

    /// The statements of the node arrived at, left in `cur`, and where
    /// execution goes from it.
    fn node_term(&mut self, at: At) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let node = self.node(frame, id)?;
        let site = self.site(frame, id)?;
        match node.kind() {
            Kind::Entry(_) | Kind::Handler(_) => {
                let inits = self.inits.clone();
                for (dst, value) in inits {
                    let value = Rvalue::Const(value);
                    self.emit(Stmt::Assign { dst, value, site })?;
                }
                self.goto(frame, id, Pin::Next)
            }
            Kind::Return(_) if self.handler => Ok(Term::Return(Vec::new())),
            Kind::Return(_) => {
                let mut results = Vec::new();
                for port in &self.declared.outputs {
                    results.push(self.demand(frame, id, Pin::Port(port.id))?);
                }
                Ok(Term::Return(results))
            }
            Kind::Branch => {
                let condition = self.demand(frame, id, Pin::Condition)?;
                // A side a constant never takes is not lowered at all.
                if let Atom::Bool(value) = condition {
                    let out = if value { Pin::True } else { Pin::False };
                    return self.goto(frame, id, out);
                }
                let then = self.follow(frame, id, Pin::True)?;
                let otherwise = self.follow(frame, id, Pin::False)?;
                Ok(Term::Branch {
                    condition,
                    then,
                    otherwise,
                })
            }
            Kind::Merge | Kind::Relay(None) => self.goto(frame, id, Pin::Next),
            Kind::Print => {
                let text = self.demand(frame, id, Pin::Message)?;
                self.emit(Stmt::Print { text, site })?;
                self.goto(frame, id, Pin::Next)
            }
            Kind::Set(variable) => self.set(frame, id, variable, site),
            Kind::Emit(signal) => {
                self.emit_signal(frame, id, signal, site)?;
                self.goto(frame, id, Pin::Next)
            }
            Kind::Call(callee) => self.call(frame, id, callee, site),
            Kind::Switch(enumeration) => self.switch(frame, id, enumeration),
            Kind::Expand(used) => self.enter(at, used),
            Kind::Outputs(_) => self.leave(at),
            Kind::Function | Kind::Macro => Err(self.refuse(frame, id, Unsupported::Placeholder)),
            Kind::Delay if self.handler => {
                let seconds = self.demand(frame, id, Pin::Seconds)?;
                let resume = self.follow(frame, id, Pin::Completed)?;
                self.resumes.push(resume);
                let part = crate::origin::number(self.resumes.len());
                Ok(Term::Wait {
                    awaited: Awaited::Time(seconds),
                    part,
                    captured: Vec::new(),
                    site,
                })
            }
            Kind::Await(signal) if self.handler && self.owns_signal(signal) => {
                let resume = self.follow(frame, id, Pin::Completed)?;
                self.resumes.push(resume);
                let part = crate::origin::number(self.resumes.len());
                Ok(Term::Wait {
                    awaited: Awaited::Signal(signal),
                    part,
                    captured: Vec::new(),
                    site,
                })
            }
            Kind::Await(_) => Err(self.refuse(frame, id, Unsupported::Wait)),
            Kind::CancelWaits => {
                let class = self.declared.owner.map(|class| self.doc.qual(class));
                let receiver = self.receiver_local;
                let (Some(class), Some(receiver)) = (class, receiver) else {
                    return Err(self.refuse(frame, id, Unsupported::Wait));
                };
                let receiver = Atom::Local(receiver);
                self.emit(Stmt::CancelWaits {
                    class,
                    receiver,
                    site,
                })?;
                self.goto(frame, id, Pin::Next)
            }
            Kind::Delay => Err(self.refuse(frame, id, Unsupported::Wait)),
            Kind::Damage | Kind::SetHealth | Kind::Death => {
                Err(self.refuse(frame, id, Unsupported::SampleGameplay))
            }
            _ => Err(Refusal::internal(
                "node without execution inputs was arrived at",
            )),
        }
    }

    /// The local of a variable declared by the function, made on first use.
    pub fn variable(&mut self, id: visual::graph::SymbolId) -> Result<LocalId, Refusal> {
        if let Some(found) = self.variables.get(&id) {
            return Ok(*found);
        }
        Err(Refusal::internal("variable of another owner"))
    }

    /// Whether `signal` is declared by the class this body belongs to.
    fn owns_signal(&self, signal: visual::graph::SymbolId) -> bool {
        let class = self.doc.symbols().instance_of(Kind::Await(signal));
        class.is_some() && class == self.declared.owner
    }

    pub fn calls_pure(&self, callee: visual::graph::SymbolId) -> bool {
        self.doc.symbols().purity(callee) == Some(Purity::Pure)
    }
}
