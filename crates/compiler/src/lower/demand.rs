//! Values: what a data input holds when execution arrives at its node.
//!
//! A wire carries one value per arrival (ADR decision 4). Pure nodes are
//! evaluated where they are first demanded, in the order the consuming node
//! lists its inputs, and the value is reused for the rest of the arrival. A
//! node that execution passed has its outputs in locals instead, and nothing
//! about them is evaluated again.

use super::consts::{constant, unfound};
use super::frames::FrameId;
use super::function::{At, Builder};
use crate::ir::{Arithmetic, Atom, Rounding, Rvalue, Stmt, Ty};
use crate::limits::Bound;
use crate::origin::Origin;
use crate::refusal::{Reason, Refusal, Unsupported};
use visual::graph::{DataType, Kind, Literal, NodeId, Operation, Pin, Service, ValueType};
use visual::semantic::{Access, Scope};

/// How many pure nodes may feed one another in a chain. Each level takes
/// several stack frames, in a debug build too, on a thread of 1 MiB or more.
const MAX_VALUE_DEPTH: u32 = 400;

impl Builder<'_, '_> {
    /// The value of the data input `pin` of `node`: what feeds it, or the
    /// value it takes while nothing does.
    pub fn demand(&mut self, frame: FrameId, node: NodeId, pin: Pin) -> Result<Atom, Refusal> {
        let source = self.view(frame)?.source.get(&(node, pin)).copied();
        if let Some((from, out)) = source {
            let atom = self.value(frame, from, out)?;
            let wanted = self.node(frame, node)?.input_type(pin);
            let Some(ValueType::Data(
                wanted @ (DataType::Object(_) | DataType::Weak(_) | DataType::Stored(_)),
            )) = wanted
            else {
                return Ok(atom);
            };
            let site = self.site(frame, node)?;
            return self.fit(atom, &self.doc.ty(wanted), site);
        }
        self.unconnected(frame, node, pin)
    }

    fn unconnected(&mut self, frame: FrameId, node: NodeId, pin: Pin) -> Result<Atom, Refusal> {
        let found = self.node(frame, node)?;
        let site = self.site(frame, node)?;
        let declared = self.doc.symbols().input_default(found.kind(), pin);
        let literal = match found.given(pin).or(declared) {
            Some(value) => value.clone(),
            None => match found.input_type(pin) {
                Some(ValueType::Data(ty)) => Literal::default_of(ty),
                _ => return Err(Refusal::internal("input without a value to take")),
            },
        };
        let value = constant(&self.doc, &literal)?;
        self.constant(value, site)
    }

    /// The value of the output `out` of `from`, producing it if it is pure.
    pub fn value(&mut self, frame: FrameId, from: NodeId, out: Pin) -> Result<Atom, Refusal> {
        if let Some(found) = self.bound.get(&(frame, from, out)) {
            return Ok(*found);
        }
        if let Some(found) = self.memo.get(&(frame, from, out)) {
            return Ok(*found);
        }
        // Values are worked out by recursion: a chain of pure nodes as long as
        // the document allows must be refused, not overflow the stack of the
        // thread that compiles.
        if self.depth >= MAX_VALUE_DEPTH {
            let graph = self.frames.get(frame)?.graph;
            let through = self.frames.through(frame)?;
            let origin = Origin::node(self.doc.authoring.id(), graph, from, &through);
            return Err(Refusal::at(Reason::TooLarge(Bound::Values), origin));
        }
        self.depth += 1;
        let evaluated = self.produce(frame, from, out);
        self.depth -= 1;
        let atom = evaluated?;
        if let Atom::Local(local) = atom {
            self.show(frame, from, out, local)?;
        }
        self.memo.insert((frame, from, out), atom);
        Ok(atom)
    }

    pub(super) fn assign(
        &mut self,
        ty: Ty,
        value: Rvalue,
        site: crate::origin::SiteId,
    ) -> Result<Atom, Refusal> {
        let dst = self.temp(ty)?;
        self.emit(Stmt::Assign { dst, value, site })?;
        Ok(Atom::Local(dst))
    }

    pub(super) fn evaluate(
        &mut self,
        frame: FrameId,
        from: NodeId,
        out: Pin,
    ) -> Result<Atom, Refusal> {
        // Every time a node is worked out is paid for, again when it repeats.
        let outer = self.at.replace((frame, from));
        let paid = self.budget.visits.take(1);
        let answer = self
            .paid(paid, Bound::Visits)
            .and_then(|()| self.node_value(frame, from, out));
        self.at = outer;
        answer
    }

    fn node_value(&mut self, frame: FrameId, from: NodeId, out: Pin) -> Result<Atom, Refusal> {
        let node = self.node(frame, from)?;
        let site = self.site(frame, from)?;
        match node.kind() {
            Kind::Literal(_) => {
                let held = node
                    .literal()
                    .ok_or(Refusal::internal("literal without value"))?;
                let value = constant(&self.doc, held)?;
                self.constant(value, site)
            }
            Kind::AddInteger => self.integer(frame, from, Arithmetic::Add, site),
            Kind::SubtractInteger => self.integer(frame, from, Arithmetic::Subtract, site),
            Kind::MultiplyInteger => self.integer(frame, from, Arithmetic::Multiply, site),
            Kind::DivideInteger => self.integer(frame, from, Arithmetic::Divide, site),
            Kind::RemainderInteger => self.integer(frame, from, Arithmetic::Remainder, site),
            Kind::Divide => self.real(frame, from, Arithmetic::Divide, site),
            Kind::Remainder => self.real(frame, from, Arithmetic::Remainder, site),
            Kind::DivideOrInteger => self.divide_or(frame, from, DataType::Integer, site),
            Kind::DivideOr => self.divide_or(frame, from, DataType::Float, site),
            Kind::Minimum => self.real(frame, from, Arithmetic::Minimum, site),
            Kind::Maximum => self.real(frame, from, Arithmetic::Maximum, site),
            Kind::Clamp => self.clamp(frame, from, site),
            Kind::Truncate => self.whole(frame, from, Rounding::Truncate, site),
            Kind::Floor => self.whole(frame, from, Rounding::Floor, site),
            Kind::Ceiling => self.whole(frame, from, Rounding::Ceiling, site),
            Kind::Round => self.whole(frame, from, Rounding::Nearest, site),
            Kind::Not => self.not(frame, from, site),
            Kind::Relate(relation, _) => self.compare(frame, from, relation, site),
            kind @ (Kind::And | Kind::Or | Kind::Select(_)) => self.lazy(frame, from, kind, site),
            Kind::Add => self.real(frame, from, Arithmetic::Add, site),
            Kind::Subtract => self.real(frame, from, Arithmetic::Subtract, site),
            Kind::Multiply => self.real(frame, from, Arithmetic::Multiply, site),
            Kind::ToFloat => {
                let value = self.demand(frame, from, Pin::Value)?;
                self.assign(Ty::Float, Rvalue::ToFloat(value), site)
            }
            Kind::Reroute | Kind::Relay(Some(_)) => self.demand(frame, from, Pin::In),
            Kind::Equal(_) => {
                let left = self.demand(frame, from, Pin::Left)?;
                let right = self.demand(frame, from, Pin::Right)?;
                self.assign(Ty::Bool, Rvalue::EnumEqual(left, right), site)
            }
            Kind::Compose(of) => self.compose((frame, from), of, site),
            Kind::Decompose(of) => self.component((frame, from), of, out, site),
            Kind::Operate(operator, of) => self.operate((frame, from), (operator, of), site),
            Kind::Same(_) => self.same((frame, from), site),
            Kind::Get(variable) => self.read(variable, frame, from),
            Kind::Make(of) => self.make(frame, from, of, site),
            Kind::Break(of) => self.split(frame, from, of, out, site),
            Kind::Field(field) => self.field(frame, from, field, site),
            Kind::With(field) => self.replace(frame, from, field, site),
            Kind::Collection(operation, ty) => self.collect(frame, from, operation, ty, out, site),
            Kind::Gather(gather, function) => self.gather((frame, from), (gather, function), site),
            Kind::Several(several) => self.several((frame, from), several, site),
            Kind::Reference(function) => self.callable((frame, from), function, site),
            Kind::Row(table) => self.row((frame, from), table, out, site),
            Kind::Service(Service::Ability(node), _) => {
                let at = At {
                    frame,
                    node: from,
                    entry: None,
                    rest: self.rest,
                };
                self.ability_read(at, node, site)
            }
            Kind::Rows(table) => self.rows(table, site),
            Kind::Timeline(timeline) => self.sample(timeline, out, site),
            Kind::Refer(refer) => self.refer((frame, from), refer, site),
            Kind::Listen(link) => {
                let dst = self.temp(Ty::Bool)?;
                self.listen((frame, from), link, Some(dst), site)?;
                Ok(Atom::Local(dst))
            }
            Kind::Call(callee) | Kind::Parent(callee) if self.calls_pure(callee) => {
                self.invoke(frame, from, callee, site)?;
                self.memo
                    .get(&(frame, from, out))
                    .copied()
                    .ok_or(Refusal::internal("call without the result asked for"))
            }
            Kind::Inputs(_) => self.tunnel_in(frame, out),
            Kind::Expand(used) => self.tunnel_out(frame, from, used, out),
            Kind::Compare => Err(self.refuse(frame, from, Unsupported::UnstatedComparison)),
            Kind::Constant | Kind::Boolean => {
                Err(self.refuse(frame, from, Unsupported::ValuelessConstant))
            }
            Kind::Health | Kind::Damage => {
                Err(self.refuse(frame, from, Unsupported::SampleGameplay))
            }
            Kind::Function | Kind::Macro => Err(self.refuse(frame, from, Unsupported::Placeholder)),
            _ => Err(Refusal::internal("value read before its node ran")),
        }
    }

    fn read(
        &mut self,
        variable: visual::graph::SymbolId,
        frame: FrameId,
        from: NodeId,
    ) -> Result<Atom, Refusal> {
        let Some(declared) = self.doc.symbols().variable(variable) else {
            let site = self.site(frame, from)?;
            return self.outside_read(variable, frame, from, site);
        };
        match declared.scope {
            Scope::Local(_) => Ok(Atom::Local(self.variable(frame, variable)?)),
            Scope::Class(_) => {
                let site = self.site(frame, from)?;
                self.member_read(variable, frame, from, site)
            }
            Scope::Member if declared.access == Access::ReadOnly => {
                let value = constant(&self.doc, &declared.default)?;
                let site = self.site(frame, from)?;
                self.constant(value, site)
            }
            Scope::Member => Err(self.refuse(frame, from, Unsupported::DocumentState)),
        }
    }

    fn make(
        &mut self,
        frame: FrameId,
        from: NodeId,
        of: visual::graph::SymbolId,
        site: crate::origin::SiteId,
    ) -> Result<Atom, Refusal> {
        let declared = self.doc.symbols().structure(of);
        let declared = declared.ok_or(Refusal::internal("make of an unknown structure"))?;
        let mut fields = Vec::new();
        for field in &declared.fields {
            fields.push(self.demand(frame, from, Pin::Port(field.id))?);
        }
        let qual = self.doc.qual(of);
        self.assign(Ty::Struct(qual), Rvalue::Make(qual, fields), site)
    }

    fn split(
        &mut self,
        frame: FrameId,
        from: NodeId,
        of: visual::graph::SymbolId,
        out: Pin,
        site: crate::origin::SiteId,
    ) -> Result<Atom, Refusal> {
        let Pin::Port(field) = out else {
            return Err(Refusal::internal("break output that is not a field"));
        };
        let whole = self.demand(frame, from, Pin::Value)?;
        let declared = self.doc.symbols().structure(of);
        let declared = declared.ok_or(Refusal::internal("break of an unknown structure"))?;
        let held = declared.fields.iter().find(|port| port.id == field);
        let held = held.ok_or(Refusal::internal("field that is not declared"))?;
        let qual = self.doc.qual(of);
        let ty = self.doc.ty(held.ty());
        self.assign(ty, Rvalue::Field(qual, self.doc.part(field), whole), site)
    }

    fn field(
        &mut self,
        frame: FrameId,
        from: NodeId,
        field: visual::graph::SymbolId,
        site: crate::origin::SiteId,
    ) -> Result<Atom, Refusal> {
        let (owner, held) = self
            .doc
            .symbols()
            .field(field)
            .ok_or(Refusal::internal("field that is not declared"))?;
        let whole = self.demand(frame, from, Pin::Value)?;
        let qual = self.doc.qual(owner.id);
        let ty = self.doc.ty(held.ty());
        self.assign(ty, Rvalue::Field(qual, self.doc.part(field), whole), site)
    }

    fn replace(
        &mut self,
        frame: FrameId,
        from: NodeId,
        field: visual::graph::SymbolId,
        site: crate::origin::SiteId,
    ) -> Result<Atom, Refusal> {
        let (owner, _) = self
            .doc
            .symbols()
            .field(field)
            .ok_or(Refusal::internal("field that is not declared"))?;
        let whole = self.demand(frame, from, Pin::Value)?;
        let value = self.demand(frame, from, Pin::Port(field))?;
        let qual = self.doc.qual(owner.id);
        let ty = Ty::Struct(qual);
        self.assign(
            ty,
            Rvalue::With(qual, self.doc.part(field), whole, value),
            site,
        )
    }

    fn collect(
        &mut self,
        frame: FrameId,
        from: NodeId,
        operation: Operation,
        ty: DataType,
        out: Pin,
        site: crate::origin::SiteId,
    ) -> Result<Atom, Refusal> {
        let node = self.node(frame, from)?;
        let mut args = Vec::new();
        for spec in node.inputs() {
            args.push(self.demand(frame, from, spec.pin)?);
        }
        let mut dsts = [None, None];
        let mut asked = None;
        for (slot, spec) in node.outputs().iter().enumerate().take(2) {
            let ValueType::Data(held) = spec.ty else {
                return Err(Refusal::internal("collection output that is not data"));
            };
            let local = self.temp(self.doc.ty(held))?;
            if let Some(place) = dsts.get_mut(slot) {
                *place = Some(local);
            }
            self.memo
                .insert((frame, from, spec.pin), Atom::Local(local));
            if spec.pin == out {
                asked = Some(Atom::Local(local));
            }
        }
        let missing = self.missing((frame, from), operation, ty)?;
        let ty = self.doc.ty(ty);
        self.emit(Stmt::Collect {
            dsts,
            op: operation,
            ty,
            args,
            missing,
            site,
        })?;
        asked.ok_or(Refusal::internal("collection output that does not exist"))
    }

    /// A data tunnel into the body of a use: the value the use was given.
    fn tunnel_in(&mut self, frame: FrameId, out: Pin) -> Result<Atom, Refusal> {
        let here = self.frames.get(frame)?;
        let (parent, user) = here
            .parent
            .ok_or(Refusal::internal("inputs of a body that was not entered"))?;
        self.demand(parent, user, out)
    }

    /// A data tunnel out of a use: what its body hands out.
    fn tunnel_out(
        &mut self,
        frame: FrameId,
        user: NodeId,
        used: visual::graph::SymbolId,
        out: Pin,
    ) -> Result<Atom, Refusal> {
        let (child, outputs) = self.outputs_of(frame, user, used)?;
        self.demand(child, outputs, out)
    }

    /// The frame of this use of a body, and the node that hands its values
    /// out.
    pub(super) fn outputs_of(
        &mut self,
        frame: FrameId,
        user: NodeId,
        used: visual::graph::SymbolId,
    ) -> Result<(FrameId, NodeId), Refusal> {
        let item = self.doc.symbols().expansion(used);
        let item = item.ok_or(Refusal::internal("use of an unknown macro"))?;
        let child = self.frame_of(frame, user, item.graph)?;
        let body = self.doc.graph(item.graph)?;
        let outputs = body
            .nodes()
            .find(|node| node.kind() == Kind::Outputs(used))
            .map(visual::graph::Node::id)
            .ok_or(Refusal::internal("macro body without outputs"))?;
        Ok((child, outputs))
    }
}

impl Builder<'_, '_> {
    /// What a lookup that finds nothing hands out: the default of what the
    /// collection holds, at any depth. Only a lookup of a value can miss
    /// without changing the collection.
    fn missing(
        &mut self,
        (frame, from): (FrameId, NodeId),
        operation: Operation,
        ty: DataType,
    ) -> Result<Option<crate::ir::Const>, Refusal> {
        let held = match (operation, ty) {
            (Operation::Get, DataType::List(of) | DataType::Map(_, of))
            | (Operation::First | Operation::Last, DataType::List(of)) => of.ty(),
            _ => return Ok(None),
        };
        // An object or a case has no default to make up, so a miss hands out
        // no object, or the first case.
        let value = unfound(&self.doc, &Literal::default_of(held));
        if !self.doc.symbols().is_complete(&value) {
            return Err(self.refuse(frame, from, Unsupported::ValuelessConstant));
        }
        constant(&self.doc, &value).map(Some)
    }
}
