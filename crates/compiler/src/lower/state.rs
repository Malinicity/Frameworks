//! What a node remembers from one arrival to the next.
//!
//! It is a field of the instance, one per node, per use of the macro that
//! holds the node and per class, beside what the author declared. It changes
//! before what follows the node runs, so whatever that makes happen already
//! sees it changed.

use super::function::{At, Builder};
use crate::ir::{Arithmetic, Atom, Class, Const, Member, Qual, Reach, Rvalue, Stmt, Term, Ty};
use crate::origin::SiteId;
use crate::refusal::{Refusal, Unsupported};
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::{Flow, Pin, Relation, SymbolId};

const NAME: &str = "kept";

/// The fields the nodes of a program need, each made once.
#[derive(Default)]
pub(super) struct States {
    known: BTreeMap<(Qual, SiteId), Qual>,
    made: Vec<(Qual, Member)>,
    /// The members reached through an object of several possible classes.
    pub reached: BTreeSet<(Qual, Reach)>,
}

impl States {
    /// The field of `class` for the node at `site`. Its identity counts down
    /// from the last one, which no document reaches.
    fn field(&mut self, class: Qual, site: SiteId, init: Const) -> Qual {
        if let Some(found) = self.known.get(&(class, site)) {
            return *found;
        }
        let id = Qual {
            document: class.document,
            id: SymbolId::new(u32::MAX - crate::origin::number(self.known.len())),
        };
        self.known.insert((class, site), id);
        let member = Member {
            id,
            name: String::from(NAME),
            ty: init.ty(),
            init,
            shown: None,
        };
        self.made.push((class, member));
        id
    }

    /// Give every class the fields its nodes need.
    pub fn settle(&mut self, classes: &mut [Class]) {
        for (owner, member) in self.made.drain(..) {
            if let Some(class) = classes.iter_mut().find(|held| held.id == owner) {
                class.members.push(member);
            }
        }
    }
}

/// The field of one node, on the running instance.
#[derive(Clone, Copy)]
struct Kept {
    class: Qual,
    field: Qual,
    receiver: Atom,
    site: SiteId,
}

impl Builder<'_, '_> {
    fn kept(&mut self, at: At, init: Const, site: SiteId) -> Result<Kept, Refusal> {
        let Some(((class, _), receiver)) = self.own.zip(self.receiver_local) else {
            return Err(self.refuse(at.frame, at.node, Unsupported::NoInstance));
        };
        Ok(Kept {
            class,
            field: self.states.field(class, site, init),
            receiver: Atom::Local(receiver),
            site,
        })
    }

    fn recall(&mut self, kept: Kept, ty: Ty) -> Result<Atom, Refusal> {
        let value = Rvalue::Member(kept.class, kept.field, kept.receiver);
        self.assign(ty, value, kept.site)
    }

    fn remember(&mut self, kept: Kept, value: Atom) -> Result<(), Refusal> {
        self.emit(Stmt::SetMember {
            class: kept.class,
            field: kept.field,
            receiver: kept.receiver,
            value,
            site: kept.site,
        })
    }

    pub(super) fn remembering(
        &mut self,
        at: At,
        flow: Flow,
        entry: Pin,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let init = match flow {
            Flow::Gate(start) | Flow::Once(start) => Const::Bool(start),
            Flow::Flip => Const::Bool(false),
            _ => Const::Int(0),
        };
        let start = match (flow, entry, &init) {
            // Resetting a node that started closed opens it.
            (Flow::Once(_), ..) => Some(Atom::Bool(false)),
            (Flow::Gate(_), Pin::Open, _) => Some(Atom::Bool(true)),
            (Flow::Gate(_), Pin::Close, _) => Some(Atom::Bool(false)),
            (_, _, Const::Bool(start)) => Some(Atom::Bool(*start)),
            (_, _, Const::Int(start)) => Some(Atom::Int(*start)),
            _ => None,
        };
        let start = start.ok_or(Refusal::internal("a node that starts with no value"))?;
        let ty = init.ty();
        let kept = self.kept(at, init, site)?;
        if entry == Pin::Toggle {
            let open = self.recall(kept, ty)?;
            let turned = self.assign(Ty::Bool, Rvalue::Not(open), site)?;
            self.remember(kept, turned)?;
            return Ok(Term::Goto(self.finish()?));
        }
        if entry != Pin::Enter {
            self.remember(kept, start)?;
            return Ok(Term::Goto(self.finish()?));
        }
        match flow {
            Flow::Gate(_) => {
                let open = self.recall(kept, ty)?;
                Ok(Term::Branch {
                    condition: open,
                    then: self.follow(frame, id, Pin::Next)?,
                    otherwise: self.finish()?,
                })
            }
            Flow::Once(_) => {
                let done = self.recall(kept, ty)?;
                let first = self.assign(Ty::Bool, Rvalue::Not(done), site)?;
                let ended = self.finish()?;
                self.only_if(first, ended, site)?;
                self.remember(kept, Atom::Bool(true))?;
                self.goto(frame, id, Pin::Next)
            }
            Flow::Times => {
                let most = self.demand(frame, id, Pin::Amount)?;
                let count = self.recall(kept, ty)?;
                let fewer = Rvalue::Compare(Relation::Less, count, most);
                let fewer = self.assign(Ty::Bool, fewer, site)?;
                let ended = self.finish()?;
                self.only_if(fewer, ended, site)?;
                let shown = self.output((frame, id), Pin::Index, Ty::Int)?;
                let value = Rvalue::Int(Arithmetic::Add, count, Atom::Int(1));
                self.emit(Stmt::Assign {
                    dst: shown,
                    value,
                    site,
                })?;
                self.remember(kept, Atom::Local(shown))?;
                self.goto(frame, id, Pin::Next)
            }
            Flow::Flip => {
                let second = self.recall(kept, ty)?;
                let shown = self.output((frame, id), Pin::Result, Ty::Bool)?;
                self.emit(Stmt::Assign {
                    dst: shown,
                    value: Rvalue::Not(second),
                    site,
                })?;
                self.remember(kept, Atom::Local(shown))?;
                Ok(Term::Branch {
                    condition: Atom::Local(shown),
                    then: self.follow(frame, id, Pin::True)?,
                    otherwise: self.follow(frame, id, Pin::False)?,
                })
            }
            Flow::Multi(count) => {
                let again = self.demand(frame, id, Pin::Loop)?;
                let random = self.demand(frame, id, Pin::Random)?;
                let first = self.demand(frame, id, Pin::Start)?;
                let seed = self.demand(frame, id, Pin::Seed)?;
                let state = self.recall(kept, ty)?;
                let args = [state, again, random, first, seed];
                let next = self.assign(Ty::Int, Rvalue::Route(count, args), site)?;
                self.remember(kept, next)?;
                let chosen = self.assign(Ty::Int, Rvalue::Routed(next), site)?;
                for at in 0..count {
                    let this = Atom::Int(i64::from(at));
                    let this = Rvalue::Compare(Relation::Equal, chosen, this);
                    let this = self.assign(Ty::Bool, this, site)?;
                    let target = self.follow(frame, id, Pin::Slot(at))?;
                    let next = self.reserve()?;
                    let term = Term::Branch {
                        condition: this,
                        then: target,
                        otherwise: next,
                    };
                    self.turn(term, next, site)?;
                }
                Ok(Term::Goto(self.finish()?))
            }
            _ => Err(Refusal::internal("a node that remembers nothing")),
        }
    }
}
