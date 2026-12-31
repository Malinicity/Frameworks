//! The nodes of an ability: what it does to the world of the core, what it
//! reads of it and what it waits for. They become uses of the support code and
//! waits, and everything else of the graph is lowered as any other.

use super::function::{At, Builder};
use crate::aid::{Aid, CUE_OPTIONAL, plain};
use crate::ir::{Atom, Awaited, Block, LocalId, Stmt, Term, Ty};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{AbilityNode, AbilityShape, Pin};

const WRONG: Refusal = Refusal::internal("an ability node that is not one of its shape");

impl Builder<'_, '_> {
    fn arguments(&mut self, at: At, node: AbilityNode) -> Result<Vec<Atom>, Refusal> {
        let mut args = Vec::new();
        for (slot, _) in (0..).zip(node.takes()) {
            args.push(self.demand(at.frame, at.node, Pin::Slot(slot))?);
        }
        if node == AbilityNode::Cue {
            for slot in CUE_OPTIONAL {
                let pin = Pin::Slot(slot);
                let wired = self.view(at.frame)?.source.contains_key(&(at.node, pin));
                let typed = self.node(at.frame, at.node)?.given(pin).is_some();
                args.push(Atom::Bool(wired || typed));
            }
        }
        Ok(args)
    }

    /// The value of a node that only looks at the world.
    pub(super) fn ability_read(
        &mut self,
        at: At,
        node: AbilityNode,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let given = node.gives().first().and_then(|part| plain(part.1));
        let ty = given.ok_or(WRONG)?;
        let args = self.arguments(at, node)?;
        let dst = self.temp(ty)?;
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(dst)]),
            what: Aid::Ability(node),
            class: None,
            args,
            site,
        })?;
        Ok(Atom::Local(dst))
    }

    pub(super) fn ability(
        &mut self,
        at: At,
        node: AbilityNode,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        match node.shape() {
            AbilityShape::Action => self.ability_action(at, node, site),
            AbilityShape::Wait => self.ability_wait(at, node, site),
            AbilityShape::Event | AbilityShape::Read => Err(WRONG),
        }
    }

    fn ability_action(&mut self, at: At, node: AbilityNode, site: SiteId) -> Result<Term, Refusal> {
        let args = self.arguments(at, node)?;
        let refusable = matches!(node, AbilityNode::Commit | AbilityNode::Apply);
        let done = if refusable {
            Some(self.temp(Ty::Bool)?)
        } else {
            None
        };
        self.emit(Stmt::Serve {
            dsts: done.map(Some).into_iter().collect(),
            what: Aid::Ability(node),
            class: None,
            args,
            site,
        })?;
        let Some(done) = done else {
            return self.goto(at.frame, at.node, Pin::Next);
        };
        // Refusals are announced by the world: with nothing connected there is
        // nothing more to say.
        let then = self.follow(at.frame, at.node, Pin::Next)?;
        let otherwise = self.follow(at.frame, at.node, Pin::False)?;
        Ok(Term::Branch {
            condition: Atom::Local(done),
            then,
            otherwise,
        })
    }

    /// Where what each output of a wait holds is left.
    fn woken(&mut self, at: At, node: AbilityNode) -> Result<Vec<LocalId>, Refusal> {
        let mut carries = Vec::new();
        for (slot, part) in (0..).zip(node.gives()) {
            let ty = plain(part.1).ok_or(WRONG)?;
            carries.push(self.output((at.frame, at.node), Pin::Slot(slot), ty)?);
        }
        Ok(carries)
    }

    fn ability_wait(&mut self, at: At, node: AbilityNode, site: SiteId) -> Result<Term, Refusal> {
        self.suspends(at)?;
        if node == AbilityNode::Condition {
            return self.until(at, site);
        }
        let args = self.arguments(at, node)?;
        let mut carries = self.woken(at, node)?;
        let goes_on = self.next_output(at)?;
        let resume = if node == AbilityNode::Repeat {
            let done = self.temp(Ty::Bool)?;
            carries.push(done);
            let then = self.follow(at.frame, at.node, Pin::Completed)?;
            let otherwise = self.follow(at.frame, at.node, Pin::Body)?;
            let block = self.reserve()?;
            let term = Term::Branch {
                condition: Atom::Local(done),
                then,
                otherwise,
            };
            self.fill(
                block,
                Block {
                    stmts: Vec::new(),
                    term,
                    site,
                },
            )?;
            block
        } else {
            self.follow(at.frame, at.node, Pin::Completed)?
        };
        self.resumes.push(resume);
        Ok(Term::Wait {
            awaited: Awaited::Ability { node, args },
            part: crate::origin::number(self.resumes.len()),
            captured: Vec::new(),
            carries,
            then: goes_on,
            site,
        })
    }

    /// Ask the condition again at every update until it holds: the part that
    /// continues begins at this very node, so it is evaluated anew.
    fn until(&mut self, at: At, site: SiteId) -> Result<Term, Refusal> {
        let met = self.demand(at.frame, at.node, Pin::Slot(0))?;
        let then = self.follow(at.frame, at.node, Pin::Completed)?;
        if met == Atom::Bool(true) {
            return Ok(Term::Goto(then));
        }
        let goes_on = self.next_output(at)?;
        let asked = At {
            rest: self.rest,
            ..at
        };
        // Parted from a Sequence, the node is asked again with less pending.
        let here = match goes_on {
            Some(_) => self.arrive(asked)?,
            None => self.arrivals.get(&at).copied().ok_or(WRONG)?,
        };
        self.resumes.push(here);
        let wait = Term::Wait {
            awaited: Awaited::Ability {
                node: AbilityNode::Condition,
                args: Vec::new(),
            },
            part: crate::origin::number(self.resumes.len()),
            captured: Vec::new(),
            carries: Vec::new(),
            then: goes_on,
            site,
        };
        let otherwise = self.reserve()?;
        self.fill(
            otherwise,
            Block {
                stmts: Vec::new(),
                term: wait,
                site,
            },
        )?;
        Ok(Term::Branch {
            condition: met,
            then,
            otherwise,
        })
    }
}
