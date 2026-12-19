//! Going over a list with a pure function, as a loop of the body, and values
//! put together from several.

use super::consts::constant;
use super::frames::FrameId;
use super::function::Builder;
use crate::ir::{Arithmetic, Atom, BlockId, Callee, LocalId, Rvalue, Stmt, Term, Ty};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{
    DataType, Gather, Literal, NodeId, Operation, Pin, Relation, Several, SymbolId, ValueType,
};

impl Builder<'_, '_> {
    /// What `gather` gives over the list on the node with `function`. A fault
    /// in the function ends the body, so nothing partial is ever seen.
    pub(super) fn gather(
        &mut self,
        (frame, node): (FrameId, NodeId),
        (gather, function): (Gather, SymbolId),
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let items = self.demand(frame, node, Pin::Value)?;
        let Ty::List(item) = self.atom_type(items)? else {
            return Err(Refusal::internal("a list that is no list"));
        };
        let found = self.node(frame, node)?;
        let given = found.outputs().first().map(|spec| spec.ty);
        let Some(ValueType::Data(given)) = given else {
            return Err(Refusal::internal("a gathering that gives nothing"));
        };
        let gives = self.doc.ty(given);
        let pins = found.inputs().iter().map(|spec| spec.pin);
        let pins: Vec<Pin> = pins.filter(|pin| matches!(pin, Pin::Port(_))).collect();
        let result = self.temp(gives.clone())?;
        // What sorts are the answers; the items only follow them.
        let answer = self.answer_type(function)?;
        let keys = match gather {
            Gather::Sort => Some(self.temp(Ty::List(Box::new(answer.clone())))?),
            _ => None,
        };
        let begins = match gather {
            Gather::Reduce => Rvalue::Use(self.demand(frame, node, Pin::Start)?),
            Gather::Any => Rvalue::Use(Atom::Bool(false)),
            Gather::All => Rvalue::Use(Atom::Bool(true)),
            Gather::Map | Gather::Filter | Gather::Sort => {
                Rvalue::Const(constant(&self.doc, &Literal::default_of(given))?)
            }
        };
        self.store(result, begins, site)?;
        if let Some(keys) = keys {
            self.store(
                keys,
                Rvalue::Const(crate::ir::Const::List(answer.clone(), Vec::new())),
                site,
            )?;
        }
        let mut extras = Vec::new();
        for pin in pins {
            extras.push(self.demand(frame, node, pin)?);
        }
        let place = self.temp(Ty::Int)?;
        self.store(place, Rvalue::Use(Atom::Int(0)), site)?;
        let length = self.temp(Ty::Int)?;
        let list = self.atom_type(items)?;
        self.collect_into(
            [Some(length), None],
            (Operation::Length, &list),
            vec![items],
            site,
        )?;
        let (header, body) = (self.reserve()?, self.reserve()?);
        let (next, done) = (self.reserve()?, self.reserve()?);
        self.turn(Term::Goto(header), header, site)?;
        let more = Rvalue::Compare(Relation::Less, Atom::Local(place), Atom::Local(length));
        let more = self.assign(Ty::Bool, more, site)?;
        self.part(more, (body, done), body, site)?;
        let item = self.assign(*item, Rvalue::Item(items, Atom::Local(place)), site)?;
        let mut args = Vec::new();
        if gather == Gather::Reduce {
            args.push(Atom::Local(result));
        }
        args.push(item);
        args.extend(extras);
        let got = self.temp(answer)?;
        self.emit(Stmt::Call {
            dsts: vec![Some(got)],
            callee: Callee::Function(self.doc.member(function), None),
            args,
            site,
        })?;
        let got = Atom::Local(got);
        match gather {
            Gather::Map => self.grow(result, &gives, got, site)?,
            Gather::Reduce => self.store(result, Rvalue::Use(got), site)?,
            Gather::Filter => {
                let kept = self.reserve()?;
                self.part(got, (kept, next), kept, site)?;
                self.grow(result, &gives, item, site)?;
            }
            Gather::Any | Gather::All => {
                let ends = self.reserve()?;
                let ways = if gather == Gather::Any {
                    (ends, next)
                } else {
                    (next, ends)
                };
                self.part(got, ways, ends, site)?;
                let answer = Atom::Bool(gather == Gather::Any);
                self.store(result, Rvalue::Use(answer), site)?;
                self.turn(Term::Goto(done), next, site)?;
            }
            Gather::Sort => {
                let keys = keys.ok_or(Refusal::internal("an order without keys"))?;
                let ty = self.atom_type(Atom::Local(keys))?;
                self.grow(keys, &ty, got, site)?;
            }
        }
        if !matches!(gather, Gather::Any | Gather::All) {
            self.turn(Term::Goto(next), next, site)?;
        }
        let after = Rvalue::Int(Arithmetic::Add, Atom::Local(place), Atom::Int(1));
        self.store(place, after, site)?;
        self.turn(Term::Goto(header), done, site)?;
        if let Some(keys) = keys {
            self.store(result, Rvalue::Arrange(items, Atom::Local(keys)), site)?;
        }
        Ok(Atom::Local(result))
    }

    /// The type of the one value `function` gives.
    fn answer_type(&self, function: SymbolId) -> Result<Ty, Refusal> {
        let symbols = self.doc.symbols();
        let found = match symbols.function(function) {
            Some(held) => held.outputs.first().map(visual::semantic::Port::ty),
            None => symbols
                .shape(function)
                .and_then(|(_, shape)| shape.answer()),
        };
        let found: Option<DataType> = found;
        let ty = found.ok_or(Refusal::internal("a function that gives nothing"))?;
        Ok(self.doc.ty(ty))
    }

    /// Go to one of two blocks by `condition`, and go on in `here`.
    fn part(
        &mut self,
        condition: Atom,
        (then, otherwise): (BlockId, BlockId),
        here: BlockId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let term = Term::Branch {
            condition,
            then,
            otherwise,
        };
        self.turn(term, here, site)
    }

    fn collect_into(
        &mut self,
        dsts: [Option<LocalId>; 2],
        (op, ty): (Operation, &Ty),
        args: Vec<Atom>,
        site: SiteId,
    ) -> Result<(), Refusal> {
        self.emit(Stmt::Collect {
            dsts,
            op,
            ty: ty.clone(),
            args,
            missing: None,
            site,
        })
    }

    /// Put `item` at the end of `list`, which is held by nobody else.
    fn grow(&mut self, list: LocalId, ty: &Ty, item: Atom, site: SiteId) -> Result<(), Refusal> {
        let grown = self.temp(ty.clone())?;
        let args = vec![Atom::Local(list), item];
        self.collect_into([Some(grown), None], (Operation::Append, ty), args, site)?;
        self.store(list, Rvalue::Use(Atom::Local(grown)), site)
    }

    /// The list of the values on the inputs, or the template they fill.
    pub(super) fn several(
        &mut self,
        (frame, node): (FrameId, NodeId),
        several: Several,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let of = match several {
            Several::List(of, _) => of,
            Several::Text(_) => visual::graph::Element::Text,
        };
        let of = DataType::List(of);
        let mut values = Vec::new();
        for at in 0..several.count() {
            values.push(self.demand(frame, node, Pin::Slot(at))?);
        }
        let ty = self.doc.ty(of);
        let list = self.temp(ty.clone())?;
        let empty = constant(&self.doc, &Literal::default_of(of))?;
        self.store(list, Rvalue::Const(empty), site)?;
        for value in values {
            self.grow(list, &ty, value, site)?;
        }
        if let Several::List(..) = several {
            return Ok(Atom::Local(list));
        }
        let template = self.demand(frame, node, Pin::Value)?;
        let filled = self.temp(Ty::Text)?;
        let args = vec![template, Atom::Local(list)];
        self.collect_into(
            [Some(filled), None],
            (Operation::Fill, &Ty::Text),
            args,
            site,
        )?;
        Ok(Atom::Local(filled))
    }

    /// The function of the object on the node, as a value of the engine.
    pub(super) fn callable(
        &mut self,
        (frame, node): (FrameId, NodeId),
        function: SymbolId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let symbols = self.doc.symbols();
        let class = symbols.membership(function).map(|(class, _)| class);
        let class = class.ok_or(Refusal::internal("a function without a class"))?;
        let (object, _) = self.place(frame, node, class, site)?;
        let method = self.title(function)?;
        let ty = Ty::Builtin(visual::graph::Builtin::Callable);
        self.assign(ty, Rvalue::Callable(object, method), site)
    }
}
