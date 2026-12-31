//! The nodes that do a frequent job of a game, as uses of the support code.

use super::function::{At, Builder};
use crate::aid::Aid;
use crate::ir::{Atom, Awaited, Block, BlockId, Const, LocalId, Qual, Rvalue, Stmt, Term, Ty};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{
    Audience, DAMAGED, Kind, MISSING, NEWER, Pin, Service, SymbolId, Until, ValueType,
};
use visual::semantic::{Caller, PEER, SENT};

/// What a node that holds a path keeps while that path runs.
const KEPT: u8 = 0;

impl Builder<'_, '_> {
    pub(super) fn service(
        &mut self,
        at: At,
        (service, of): (Service, Option<SymbolId>),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        match service {
            Service::Spawn => self.spawn(at, of, site),
            Service::Measure => self.measure(at, site),
            Service::Find => self.seek(at, (Aid::Find, of), site),
            Service::Load => self.seek(at, (Aid::Load, of), site),
            Service::Slide(space) => self.told(at, (service, Aid::Slide(space), of), site),
            Service::Ray(space) => self.told(at, (service, Aid::Ray(space), of), site),
            Service::Overlap(space) => self.told(at, (service, Aid::Overlap(space), of), site),
            Service::Line(space) => self.told(at, (service, Aid::Line(space), of), site),
            Service::Warn => self.told(at, (service, Aid::Warn, of), site),
            Service::Complain => self.told(at, (service, Aid::Complain, of), site),
            Service::Create => self.told(at, (service, Aid::Make, of), site),
            Service::Animate(until) => self.begun(at, (service, Aid::Animate, until), site),
            Service::Sound(until) => self.begun(at, (service, Aid::Sound, until), site),
            Service::Change(moved, until) => {
                self.begun(at, (service, Aid::Change(moved), until), site)
            }
            Service::Walk(space, until) => self.begun(at, (service, Aid::Walk(space), until), site),
            Service::Head(space) => self.told(at, (service, Aid::Head(space), of), site),
            Service::ShowValue => self.told(at, (service, Aid::ShowValue, of), site),
            Service::ShowText => self.told(at, (service, Aid::ShowText, of), site),
            Service::Save => self.begun(at, (service, Aid::Save, Until::Started), site),
            Service::Restore => self.restored(at, of, site),
            Service::Delete => self.deleted(at, site),
            Service::Host(by) => self.begun(at, (service, Aid::Host(by), Until::Started), site),
            Service::Join(by) => self.begun(at, (service, Aid::Join(by), Until::Started), site),
            Service::Leave => self.told(at, (service, Aid::Leave, of), site),
            Service::Sender => self.told(at, (service, Aid::Sender, of), site),
            Service::Peer => self.told(at, (service, Aid::Peer, of), site),
            Service::Rules => self.told(at, (service, Aid::Rules, of), site),
            Service::Entrust => self.told(at, (service, Aid::Entrust, of), site),
            Service::Selected => self.told(at, (service, Aid::Selected, of), site),
            Service::Rename => self.told(at, (service, Aid::Rename, of), site),
            Service::Ability(node) => self.ability(at, node, site),
            Service::Report(severity) => self.told(at, (service, Aid::Report(severity), of), site),
        }
    }

    /// The object that runs the body.
    fn runner(&self) -> Result<Atom, Refusal> {
        let local = self.receiver_local.map(Atom::Local);
        local.ok_or(Refusal::internal("a job of the engine without an object"))
    }

    fn looked_for(&self, of: Option<SymbolId>) -> Option<Qual> {
        of.map(|of| {
            let structure = self.doc.symbols().structure(of);
            structure.map_or_else(|| self.doc.class(of), |_| self.doc.qual(of))
        })
    }

    /// The inputs of the node, after the object that runs it where the
    /// support code asks for it.
    fn given(&mut self, at: At, service: Service) -> Result<Vec<Atom>, Refusal> {
        let mut args = Vec::new();
        if service.runs_as().is_some() && !service.waits() {
            args.push(self.runner()?);
        }
        for slot in (0..).zip(service.takes()).map(|(slot, _)| slot) {
            args.push(self.demand(at.frame, at.node, Pin::Slot(slot))?);
        }
        Ok(args)
    }

    /// Where an output goes, if the node has it.
    fn slot(&mut self, at: At, slot: u8) -> Result<Option<LocalId>, Refusal> {
        let pin = Pin::Slot(slot);
        let node = self.node(at.frame, at.node)?;
        let found = node.outputs().iter().find(|held| held.pin == pin);
        let Some(ValueType::Data(ty)) = found.map(|held| held.ty) else {
            return Ok(None);
        };
        let ty = self.doc.ty(ty);
        self.output((at.frame, at.node), pin, ty).map(Some)
    }

    /// Ask others to run a function of an object.
    pub(super) fn send(
        &mut self,
        at: At,
        (to, function): (Audience, SymbolId),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let class = self.doc.symbols().instance_of(Kind::Send(to, function));
        let class = class.ok_or(Refusal::internal("a request without an object"))?;
        let object = self.receiver(frame, id, class)?;
        let name = self.temp(Ty::Text)?;
        let value = Rvalue::Const(Const::Text(self.title(function)?));
        self.emit(Stmt::Assign {
            dst: name,
            value,
            site,
        })?;
        let asked = self.doc.member(function);
        let remote = self.family.remote(self.doc.class(class), asked);
        let (remote, _) = remote.ok_or(Refusal::internal("a request nobody can be asked"))?;
        let decides = Atom::Bool(remote.caller == Caller::Authority);
        let mut args = Vec::from([object, Atom::Local(name), decides]);
        if to == Audience::One {
            args.push(self.demand(frame, id, PEER)?);
        }
        for spec in self.node(frame, id)?.inputs() {
            if matches!(spec.pin, Pin::Port(_)) {
                args.push(self.demand(frame, id, spec.pin)?);
            }
        }
        let sent = self.output((frame, id), SENT, Ty::Bool)?;
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(sent)]),
            what: Aid::Send(to),
            class: None,
            args,
            site,
        })?;
        self.goto(frame, id, Pin::Next)
    }

    /// One that always goes on, with all it gives.
    fn told(
        &mut self,
        at: At,
        (service, what, of): (Service, Aid, Option<SymbolId>),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let args = self.given(at, service)?;
        let mut dsts = Vec::new();
        for slot in (0..).zip(service.gives()).map(|(slot, _)| slot) {
            dsts.push(self.slot(at, slot)?);
        }
        let class = self.looked_for(of);
        self.emit(Stmt::Serve {
            dsts,
            what,
            class,
            args,
            site,
        })?;
        self.goto(at.frame, at.node, Pin::Next)
    }

    /// Start something, and go on at once or when it ends.
    fn begun(
        &mut self,
        at: At,
        (service, what, until): (Service, Aid, Until),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        if until == Until::Ended {
            self.suspends(at)?;
        }
        let args = self.given(at, service)?;
        let saved = args.first().filter(|_| what == Aid::Save).copied();
        let class = match saved.map(|value| self.atom_type(value)).transpose()? {
            Some(Ty::Struct(of)) => Some(of),
            _ => None,
        };
        let done = self.temp(Ty::Bool)?;
        if until == Until::Started {
            self.emit(Stmt::Serve {
                dsts: Vec::from([Some(done)]),
                what,
                class,
                args,
                site,
            })?;
            return self.parted(at, done, Pin::Next);
        }
        let late = self.temp(Ty::Bool)?;
        let resume = self.reserve()?;
        let term = self.parted(at, done, Pin::Completed)?;
        let stmts = Vec::new();
        self.fill(resume, Block { stmts, term, site })?;
        self.resumes.push(resume);
        Ok(Term::Wait {
            then: None,
            awaited: Awaited::End { what, args },
            part: crate::origin::number(self.resumes.len()),
            captured: Vec::new(),
            carries: Vec::from([done, late]),
            site,
        })
    }

    /// Read a structure from a file, and go out by what came of it.
    fn restored(&mut self, at: At, of: Option<SymbolId>, site: SiteId) -> Result<Term, Refusal> {
        let args = self.given(at, Service::Restore)?;
        let [loaded, missing, damaged] = [
            self.temp(Ty::Bool)?,
            self.temp(Ty::Bool)?,
            self.temp(Ty::Bool)?,
        ];
        let (value, version) = (self.slot(at, 0)?, self.slot(at, 1)?);
        let class = self.looked_for(of);
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(loaded), Some(missing), Some(damaged), value, version]),
            what: Aid::Restore,
            class,
            args,
            site,
        })?;
        let mut follow = |pin| self.follow(at.frame, at.node, pin);
        let (then, none) = (follow(Pin::Next)?, follow(MISSING)?);
        let (harmed, newer) = (
            self.failed(at, DAMAGED, site)?,
            self.failed(at, NEWER, site)?,
        );
        let rest = self.either(damaged, (harmed, newer), site)?;
        let otherwise = self.either(missing, (none, rest), site)?;
        Ok(Term::Branch {
            condition: Atom::Local(loaded),
            then,
            otherwise,
        })
    }

    /// Delete a save, and go out by whether it could. Whether there was one
    /// is given on the way.
    fn deleted(&mut self, at: At, site: SiteId) -> Result<Term, Refusal> {
        let args = self.given(at, Service::Delete)?;
        let done = self.temp(Ty::Bool)?;
        let existed = self.slot(at, 0)?;
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(done), existed]),
            what: Aid::Delete,
            class: None,
            args,
            site,
        })?;
        self.parted(at, done, Pin::Next)
    }

    /// Do `what`, which finds an object or not, and say whether it did.
    fn sought(
        &mut self,
        at: At,
        (what, of): (Aid, Option<SymbolId>),
        args: Vec<Atom>,
        site: SiteId,
    ) -> Result<LocalId, Refusal> {
        let found = self.temp(Ty::Bool)?;
        let value = self.slot(at, 0)?;
        let class = self.looked_for(of);
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(found), value]),
            what,
            class,
            args,
            site,
        })?;
        Ok(found)
    }

    fn seek(
        &mut self,
        at: At,
        (what, of): (Aid, Option<SymbolId>),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let service = if what == Aid::Find {
            Service::Find
        } else {
            Service::Load
        };
        let args = self.given(at, service)?;
        let found = self.sought(at, (what, of), args, site)?;
        self.parted(at, found, Pin::Next)
    }

    /// Go out by `out` when it was found, and by Failed when not.
    fn parted(&mut self, at: At, found: LocalId, out: Pin) -> Result<Term, Refusal> {
        let then = if out == Pin::Body {
            self.held(at, Pin::Body, Pin::Continue)?
        } else {
            self.follow(at.frame, at.node, out)?
        };
        let site = self.site(at.frame, at.node)?;
        let otherwise = self.failed(at, Pin::False, site)?;
        Ok(Term::Branch {
            condition: Atom::Local(found),
            then,
            otherwise,
        })
    }

    /// Where a job that failed goes on. With nothing connected to that output
    /// the game says it, because its author would have no way to know.
    fn failed(&mut self, at: At, out: Pin, site: SiteId) -> Result<BlockId, Refusal> {
        let after = self.follow(at.frame, at.node, out)?;
        if self.view(at.frame)?.next.contains_key(&(at.node, out)) {
            return Ok(after);
        }
        let node = self.node(at.frame, at.node)?;
        let label = node.outputs().iter().find(|held| held.pin == out);
        let label = label.map_or("", |held| held.label());
        let said = [
            node.title(),
            ": ",
            label,
            ", and nothing is connected to it",
        ]
        .concat();
        let text = self.temp(Ty::Text)?;
        let id = self.reserve()?;
        let stmts = Vec::from([
            Stmt::Assign {
                dst: text,
                value: Rvalue::Const(Const::Text(said)),
                site,
            },
            Stmt::Serve {
                dsts: Vec::new(),
                what: Aid::Warn,
                class: None,
                args: Vec::from([Atom::Local(text)]),
                site,
            },
        ]);
        let term = Term::Goto(after);
        self.fill(id, Block { stmts, term, site })?;
        Ok(id)
    }

    /// Create the scene, run what its author wrote on it, and then add it.
    fn spawn(&mut self, at: At, of: Option<SymbolId>, site: SiteId) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        if at.entry != Some(Pin::Continue) {
            let scene = self.demand(frame, id, Pin::Slot(0))?;
            let args = Vec::from([scene]);
            let found = self.sought(at, (Aid::Create, of), args, site)?;
            return self.parted(at, found, Pin::Body);
        }
        let made = self.slot(at, 0)?;
        let made = made.ok_or(Refusal::internal("a scene that is not given"))?;
        let path = self.demand(frame, id, Pin::Slot(1))?;
        let later = self.demand(frame, id, Pin::Slot(2))?;
        let args = Vec::from([self.runner()?, Atom::Local(made), path, later]);
        let found = self.sought(at, (Aid::Place, of), args, site)?;
        self.parted(at, found, Pin::Next)
    }

    fn measure(&mut self, at: At, site: SiteId) -> Result<Term, Refusal> {
        let since = self.own(at, KEPT, Ty::Int)?;
        if at.entry != Some(Pin::Continue) {
            self.emit(Stmt::Serve {
                dsts: Vec::from([Some(since)]),
                what: Aid::Begin,
                class: None,
                args: Vec::new(),
                site,
            })?;
            return Ok(Term::Goto(self.held(at, Pin::Body, Pin::Continue)?));
        }
        let name = self.demand(at.frame, at.node, Pin::Slot(0))?;
        self.emit(Stmt::Serve {
            dsts: Vec::new(),
            what: Aid::End,
            class: None,
            args: Vec::from([name, Atom::Local(since)]),
            site,
        })?;
        self.goto(at.frame, at.node, Pin::Next)
    }
}
