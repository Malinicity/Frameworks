//! Signals of objects: emitting them, waiting for them, and joining them to
//! functions.

use super::frames::FrameId;
use super::function::{At, Builder};
use crate::ir::{Atom, Awaited, Block, LocalId, SignalId, Stmt, Term, Ty};
use crate::origin::SiteId;
use crate::refusal::{Refusal, Unsupported};
use visual::graph::{Kind, Listen, NodeId, Pin, SymbolId, ValueType};
use visual::semantic::{SOURCE_LOST, TIMED_OUT};

impl Builder<'_, '_> {
    /// A signal of the instance the body runs as.
    pub(super) fn own_signal(&self, signal: SymbolId) -> Option<SignalId> {
        let named = self.doc.signal(signal)?;
        let own = self.own.map(|(class, _)| class);
        let of_engine = self.family.kin(named.owner).is_none();
        match own.filter(|_| !of_engine) {
            Some(owner) => Some(SignalId { owner, ..named }),
            None => Some(named),
        }
    }

    /// The signal `node` uses and the object that has it: the one connected,
    /// or the instance the body runs as.
    fn source(
        &mut self,
        (frame, node): (FrameId, NodeId),
        signal: SymbolId,
        site: SiteId,
    ) -> Result<(SignalId, Atom), Refusal> {
        let symbols = self.doc.symbols();
        let Some(owner) = symbols.instance_of(Kind::Emit(signal)) else {
            return Err(self.refuse(frame, node, Unsupported::DocumentSignal));
        };
        let named = self.doc.signal(signal);
        let mut named = named.ok_or(Refusal::internal("use of an unknown signal"))?;
        if self.family.kin(named.owner).is_none() {
            return Ok((named, self.receiver(frame, node, owner)?));
        }
        let (source, place) = self.place(frame, node, owner, site)?;
        if let Some(class) = place {
            named.owner = class;
        }
        Ok((named, source))
    }

    pub(super) fn emit_signal(
        &mut self,
        frame: FrameId,
        node: NodeId,
        signal: SymbolId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let (signal, receiver) = self.source((frame, node), signal, site)?;
        let mut args = Vec::new();
        for spec in self.node(frame, node)?.inputs() {
            if matches!(spec.pin, Pin::Port(_)) {
                args.push(self.demand(frame, node, spec.pin)?);
            }
        }
        self.emit(Stmt::Emit {
            signal,
            receiver,
            args,
            site,
        })
    }

    /// Join a signal to a function, undo it, or leave in `dst` whether it is.
    pub(super) fn listen(
        &mut self,
        (frame, node): (FrameId, NodeId),
        link: Listen,
        dst: Option<LocalId>,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let (signal, source) = self.source((frame, node), link.signal, site)?;
        if !link.takes_method() {
            return self.emit(Stmt::Unbind {
                signal,
                source,
                site,
            });
        }
        let method = link.method;
        let method = method.ok_or(Refusal::internal("a connection without a function"))?;
        let symbols = self.doc.symbols();
        let class = symbols.membership(method).map(|(class, _)| class);
        let class = class.ok_or(Refusal::internal("a function without a class"))?;
        let given = self.view(frame)?.source.contains_key(&(node, Pin::Value));
        let receiver = if given {
            self.demand(frame, node, Pin::Value)?
        } else {
            Atom::Local(self.itself(class)?)
        };
        self.emit(Stmt::Listen {
            dst,
            tie: link.tie,
            signal,
            method: self.title(method)?,
            source,
            receiver,
            site,
        })
    }

    /// What the engine calls the function `method` of a class.
    pub(super) fn title(&self, method: SymbolId) -> Result<String, Refusal> {
        let symbols = self.doc.symbols();
        let name = match symbols.function(method) {
            Some(function) => self.doc.authoring.name(function.graph),
            None => symbols.shape(method).map(|([_, name], _)| name),
        };
        let name = name.ok_or(Refusal::internal("a function without a name"))?;
        Ok(String::from(visual::semantic::unqualified(name)))
    }

    /// Suspend until `signal` is emitted, its time runs out or the object
    /// that has it is gone. One part continues after all three, and the wait
    /// tells it which it was.
    pub(super) fn wait_signal(
        &mut self,
        at: At,
        signal: SymbolId,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        self.suspends(at)?;
        let (frame, id) = (at.frame, at.node);
        let limit = self.demand(frame, id, Pin::Seconds)?;
        let (signal, source) = self.source((frame, id), signal, site)?;
        let done = self.output((frame, id), Pin::Found, Ty::Bool)?;
        let late = self.output((frame, id), TIMED_OUT, Ty::Bool)?;
        let mut carries = Vec::from([done, late]);
        for spec in self.node(frame, id)?.outputs() {
            if let (Pin::Port(_), ValueType::Data(ty)) = (spec.pin, spec.ty) {
                carries.push(self.output((frame, id), spec.pin, self.doc.ty(ty))?);
            }
        }
        let completed = self.follow(frame, id, Pin::Completed)?;
        let timed = self.follow(frame, id, TIMED_OUT)?;
        let lost = self.follow(frame, id, SOURCE_LOST)?;
        let missed = self.either(late, (timed, lost), site)?;
        let resume = self.either(done, (completed, missed), site)?;
        self.resumes.push(resume);
        Ok(Term::Wait {
            then: None,
            awaited: Awaited::Signal {
                signal,
                source,
                limit,
            },
            part: crate::origin::number(self.resumes.len()),
            captured: Vec::new(),
            carries,
            site,
        })
    }

    /// A block that goes to one of two by what `flag` holds.
    pub(super) fn either(
        &mut self,
        flag: LocalId,
        (then, otherwise): (crate::ir::BlockId, crate::ir::BlockId),
        site: SiteId,
    ) -> Result<crate::ir::BlockId, Refusal> {
        if then == otherwise {
            return Ok(then);
        }
        let id = self.reserve()?;
        let term = Term::Branch {
            condition: Atom::Local(flag),
            then,
            otherwise,
        };
        let stmts = Vec::new();
        self.fill(id, Block { stmts, term, site })?;
        Ok(id)
    }
}
