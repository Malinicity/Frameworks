//! Members of classes: reading, writing, emitting and calling on an object.
//!
//! A node that uses a member works on the object connected to its target, or
//! on the running instance when nothing is connected and the function belongs
//! to that class (ADR decision 6). The receiver is always an explicit atom, so
//! a fault for a null or vanished object is raised at the node that used it.

use super::frames::FrameId;
use super::function::Builder;
use super::natives::Doing;
use crate::ir::{Atom, Callee, LocalId, Qual, Reach, Rvalue, Stmt, Ty};
use crate::native::Act;
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{NodeId, Pin, SymbolId};
use visual::semantic::{Native, NativeSort, Scope, Shape};

impl Builder<'_, '_> {
    /// The object a member node works on.
    pub(super) fn receiver(
        &mut self,
        frame: FrameId,
        node: NodeId,
        class: SymbolId,
    ) -> Result<Atom, Refusal> {
        if self.view(frame)?.source.contains_key(&(node, Pin::Target)) {
            return self.demand(frame, node, Pin::Target);
        }
        let wanted = self.doc.object(class);
        let site = self.site(frame, node)?;
        self.fit(Atom::Local(self.itself(class)?), &wanted, site)
    }

    /// The instance the body runs as, where it is one of `class`.
    pub(super) fn itself(&self, class: SymbolId) -> Result<LocalId, Refusal> {
        let own = self.declared.runs_for();
        let runs = own.is_some_and(|owner| self.doc.symbols().inherits(owner, class));
        let local = self.receiver_local.filter(|_| runs);
        local.ok_or(Refusal::internal("a member used without an object"))
    }

    /// The object a node works on and the one class it is of, or nothing
    /// where it may be of several. `class` is of the project.
    pub(super) fn place(
        &mut self,
        frame: FrameId,
        node: NodeId,
        class: SymbolId,
        site: SiteId,
    ) -> Result<(Atom, Option<Qual>), Refusal> {
        if !self.view(frame)?.source.contains_key(&(node, Pin::Target)) {
            let local = self.itself(class)?;
            return Ok((Atom::Local(local), self.own.map(|(class, _)| class)));
        }
        let given = self.demand(frame, node, Pin::Target)?;
        let Ty::Object(wanted, holding) = self.doc.object(class) else {
            return Err(Refusal::internal("an object of something else"));
        };
        let [only] = self.family.among(wanted) else {
            return Ok((given, None));
        };
        let given = self.fit(given, &Ty::Object(*only, holding), site)?;
        Ok((given, Some(*only)))
    }

    /// What reaches `member` on an object whose class is only known when it
    /// runs.
    pub(super) fn any(&mut self, member: Qual, reach: Reach) -> Callee {
        self.states.reached.insert((member, reach));
        Callee::Any(member, reach)
    }

    /// Read a member of a class of the project.
    fn look(
        &mut self,
        member: SymbolId,
        (frame, node): (FrameId, NodeId),
        class: SymbolId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let (receiver, place) = self.place(frame, node, class, site)?;
        let ty = self.doc.symbols().variable_type(member);
        let ty = self.doc.ty(ty.ok_or(Refusal::internal("unknown member"))?);
        let member = self.doc.member(member);
        if let Some(class) = place {
            return self.assign(ty, Rvalue::Member(class, member, receiver), site);
        }
        let dst = self.temp(ty)?;
        let callee = self.any(member, Reach::Read);
        self.emit(Stmt::Call {
            dsts: Vec::from([Some(dst)]),
            callee,
            args: Vec::from([receiver]),
            site,
        })?;
        Ok(Atom::Local(dst))
    }

    /// Write a member of a class of the project.
    fn assign_member(
        &mut self,
        member: SymbolId,
        (frame, node): (FrameId, NodeId),
        class: SymbolId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let (receiver, place) = self.place(frame, node, class, site)?;
        let value = self.demand(frame, node, Pin::Value)?;
        let field = self.doc.member(member);
        if let Some(class) = place {
            return self.emit(Stmt::SetMember {
                class,
                field,
                receiver,
                value,
                site,
            });
        }
        let callee = self.any(field, Reach::Write);
        self.emit(Stmt::Call {
            dsts: Vec::new(),
            callee,
            args: Vec::from([receiver, value]),
            site,
        })
    }

    fn class_of(&self, variable: SymbolId) -> Option<SymbolId> {
        match self.doc.symbols().variable(variable)?.scope {
            Scope::Class(owner) => Some(owner),
            Scope::Member | Scope::Local(_) => None,
        }
    }

    /// The value a `Get` of a variable of a class yields.
    pub(super) fn member_read(
        &mut self,
        variable: SymbolId,
        frame: FrameId,
        from: NodeId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let class = self
            .class_of(variable)
            .ok_or(Refusal::internal("member without a class"))?;
        self.look(variable, (frame, from), class, site)
    }

    pub(super) fn member_write(
        &mut self,
        variable: SymbolId,
        frame: FrameId,
        node: NodeId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let class = self
            .class_of(variable)
            .ok_or(Refusal::internal("member without a class"))?;
        self.assign_member(variable, (frame, node), class, site)
    }

    /// `atom` as a value of type `wanted`: a reference to an instance of a
    /// class is one to an instance of any class it inherits from, and it is
    /// held weakly or not as `wanted` says.
    pub(super) fn fit(&mut self, atom: Atom, wanted: &Ty, site: SiteId) -> Result<Atom, Refusal> {
        let (Ty::Object(..) | Ty::Weak(_) | Ty::Stored(_)) = wanted else {
            return Ok(atom);
        };
        if self.atom_type(atom)? == *wanted {
            return Ok(atom);
        }
        self.assign(wanted.clone(), Rvalue::Recast(atom, wanted.clone()), site)
    }

    /// The value a `Get` of a member of another document or of the engine
    /// yields.
    pub(super) fn outside_read(
        &mut self,
        member: SymbolId,
        frame: FrameId,
        from: NodeId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let symbols = self.doc.symbols();
        let (_, shape) = symbols
            .shape(member)
            .ok_or(Refusal::internal("read of an unknown variable"))?;
        if let Shape::Constant(value) = shape {
            let value = super::consts::constant(&self.doc, value)?;
            return self.constant(value, site);
        }
        if let Some(found @ (owner, _)) = symbols.native_member(member) {
            let what = self.doc.native(found, Doing::Read)?;
            let receiver = self.native_receiver(frame, from, owner, true)?;
            let ty = what.result.as_ref().map(|slot| slot.ty.clone());
            let dst = self.temp(ty.ok_or(Refusal::internal("a read that gives nothing"))?)?;
            self.emit(Stmt::Native {
                dst: Some(dst),
                what: Box::new(what),
                receiver,
                args: Vec::new(),
                site,
            })?;
            return Ok(Atom::Local(dst));
        }
        let taken = symbols.taken(member);
        let (import, _) = taken.ok_or(Refusal::internal("an unknown member"))?;
        self.look(member, (frame, from), import.id, site)
    }

    /// What a `Set` of a member of another document or of the engine does.
    pub(super) fn outside_write(
        &mut self,
        member: SymbolId,
        frame: FrameId,
        node: NodeId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        if let Some(found @ (owner, _)) = self.doc.symbols().native_member(member) {
            let what = self.doc.native(found, Doing::Write)?;
            let receiver = self.native_receiver(frame, node, owner, true)?;
            let value = self.demand(frame, node, Pin::Value)?;
            return self.emit(Stmt::Native {
                dst: None,
                what: Box::new(what),
                receiver,
                args: Vec::from([Some(value)]),
                site,
            });
        }
        let taken = self.doc.symbols().taken(member);
        let (import, _) = taken.ok_or(Refusal::internal("an unknown member"))?;
        self.assign_member(member, (frame, node), import.id, site)
    }

    /// What a use of a member of `owner` works on: an object or a value of
    /// the engine, or nothing for what everybody shares.
    fn native_receiver(
        &mut self,
        frame: FrameId,
        node: NodeId,
        owner: &Native,
        instance: bool,
    ) -> Result<Option<Atom>, Refusal> {
        if !instance || owner.instance().is_none() {
            return Ok(None);
        }
        if owner.sort == NativeSort::Builtin {
            return self.demand(frame, node, Pin::Target).map(Some);
        }
        // The instance the body runs as is worked on as it is.
        if !self.view(frame)?.source.contains_key(&(node, Pin::Target)) {
            return Ok(Some(Atom::Local(self.itself(owner.id)?)));
        }
        self.receiver(frame, node, owner.id).map(Some)
    }

    /// A call to a function of the engine made by `node`.
    pub(super) fn native_call(
        &mut self,
        frame: FrameId,
        node: NodeId,
        callee: SymbolId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let found = self.doc.symbols().native_member(callee);
        let (owner, member) = found.ok_or(Refusal::internal("an unknown native function"))?;
        let what = self.doc.native((owner, member), Doing::Call)?;
        let Shape::Function {
            inputs, outputs, ..
        } = &member.shape
        else {
            return Err(Refusal::internal(
                "a call of something that is not a function",
            ));
        };
        let receiver = self.native_receiver(frame, node, owner, member.needs_instance())?;
        let mut args = Vec::with_capacity(inputs.len());
        let mut given = Vec::with_capacity(inputs.len());
        for taken in inputs {
            let pin = Pin::Port(taken.port.id);
            let wired = self.view(frame)?.source.contains_key(&(node, pin));
            given.push(wired || self.node(frame, node)?.given(pin).is_some());
        }
        let last = given.iter().rposition(|given| *given);
        for (at, taken) in inputs.iter().enumerate() {
            let pin = Pin::Port(taken.port.id);
            // The functions of a value type take every argument, and one that
            // is called by its name takes all before the last it is given.
            let within = last.is_some_and(|last| at <= last);
            let asked = !taken.optional
                || owner.sort == NativeSort::Builtin
                || (matches!(what.act, Act::Invoke { .. }) && within);
            let given = given.get(at) == Some(&true);
            args.push(if given || asked {
                Some(self.demand(frame, node, pin)?)
            } else {
                None
            });
        }
        let mut dst = None;
        if let (Some(slot), Some(taken)) = (&what.result, outputs.first()) {
            let pin = Pin::Port(taken.port.id);
            let ty = slot.ty.clone();
            dst = Some(if self.calls_pure(callee) {
                let local = self.temp(ty)?;
                self.memo.insert((frame, node, pin), Atom::Local(local));
                self.show(frame, node, pin, local)?;
                local
            } else {
                self.output((frame, node), pin, ty)?
            });
        }
        self.emit(Stmt::Native {
            dst,
            what: Box::new(what),
            receiver,
            args,
            site,
        })
    }
}
