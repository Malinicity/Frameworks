//! What execution does at each node it arrives at.

use super::frames::Frames;
use super::function::{At, Builder};
use crate::ir::{Atom, Awaited, Rvalue, Stmt, Term};
use crate::origin::SiteId;
use crate::refusal::{Refusal, Unsupported};
use visual::graph::{Kind, Pin, Refer};

impl Builder<'_, '_> {
    /// The statements of the node arrived at, left in `cur`, and where
    /// execution goes from it.
    pub(super) fn node_term(&mut self, at: At) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let node = self.node(frame, id)?;
        let site = self.site(frame, id)?;
        if node.properties().development && self.guarding != Some(at) {
            let out = node.way_out();
            return self.only_in_debug(at, node.kind(), out);
        }
        match node.kind() {
            Kind::Entry(_) | Kind::Handler(_) => self.begin(at, Pin::Next, site),
            kind @ Kind::Service(..) if kind.begins() => self.begin(at, Pin::Next, site),
            Kind::Return(_) if frame != Frames::ROOT => self.hand_back(at, site),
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
            Kind::Call(callee) if self.doc.symbols().waits(callee) => {
                self.run_in_place(at, callee, site)
            }
            Kind::Call(callee) | Kind::Parent(callee) => self.call(frame, id, callee, site),
            Kind::Send(to, callee) => self.send(at, (to, callee), site),
            Kind::Switch(enumeration) => self.switch(frame, id, enumeration),
            Kind::Expand(used) => self.enter(at, used),
            Kind::Outputs(_) => self.leave(at),
            Kind::Function | Kind::Macro => Err(self.refuse(frame, id, Unsupported::Placeholder)),
            Kind::Flow(flow) => self.flow(at, flow, site),
            Kind::Refer(Refer::Cast(of, class)) => self.cast((frame, id), (of, class), site),
            Kind::Service(service, of) => self.service(at, (service, of), site),
            Kind::Delay => {
                let seconds = self.demand(frame, id, Pin::Seconds)?;
                self.wait(at, Awaited::Time(seconds), site)
            }
            Kind::Await(signal) => self.wait_signal(at, signal, site),
            Kind::Listen(link) => {
                self.listen((frame, id), link, None, site)?;
                self.goto(frame, id, Pin::Next)
            }
            Kind::Timeline(timeline) => self.steer(at, timeline, site),
            Kind::CancelWaits => {
                let own = self.own.zip(self.receiver_local);
                let Some(((class, _), receiver)) = own else {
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
            Kind::Damage | Kind::SetHealth | Kind::Death => {
                Err(self.refuse(frame, id, Unsupported::SampleGameplay))
            }
            _ => Err(Refusal::internal(
                "node without execution inputs was arrived at",
            )),
        }
    }

    /// The beginning of a body, which goes on by `out`: its variables take the
    /// values they start with.
    pub(super) fn begin(&mut self, at: At, out: Pin, site: SiteId) -> Result<Term, Refusal> {
        let inits = self.inits.clone();
        for (_, dst, value) in inits.into_iter().filter(|held| held.0 == at.frame) {
            let value = Rvalue::Const(value);
            self.emit(Stmt::Assign { dst, value, site })?;
        }
        self.goto(at.frame, at.node, out)
    }

    /// Suspend until `awaited`, and go on after the node with whatever is
    /// pending here.
    pub(super) fn wait(&mut self, at: At, awaited: Awaited, site: SiteId) -> Result<Term, Refusal> {
        self.suspends(at)?;
        let then = self.next_output(at)?;
        let resume = self.follow(at.frame, at.node, Pin::Completed)?;
        self.resumes.push(resume);
        Ok(Term::Wait {
            then,
            awaited,
            part: crate::origin::number(self.resumes.len()),
            captured: Vec::new(),
            carries: Vec::new(),
            site,
        })
    }

    /// A wait needs a handler, and an instance that sees time pass.
    pub(super) fn suspends(&mut self, at: At) -> Result<(), Refusal> {
        if self.handler && self.steps() {
            Ok(())
        } else {
            Err(self.refuse(at.frame, at.node, Unsupported::Wait))
        }
    }

    /// Whether what this body belongs to sees time pass: a node has a step of
    /// its own, and an ability is updated by the world it runs in.
    fn steps(&self) -> bool {
        let symbols = self.doc.symbols();
        let owner = self.declared.runs_for();
        let node = owner.is_some_and(|class| symbols.engine_lineage(class).contains(&"Node"));
        node || self.of_ability()
    }

    pub(super) fn of_ability(&self) -> bool {
        let symbols = self.doc.symbols();
        let owner = self.declared.runs_for();
        owner.is_some_and(|class| symbols.class(class).is_some_and(|held| held.ability))
    }
}
