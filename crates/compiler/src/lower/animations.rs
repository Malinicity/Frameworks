//! State machines of animations: which classes build each, and which of their
//! variables each parameter is.
//!
//! A machine names its class and the way to the player with its clips. The
//! class and its heirs build it. A parameter is the boolean variable of the
//! class that has its name, so logic sets it with the node that sets any
//! variable, and a name that is none is refused here.

use super::doc::Doc;
use super::family::Family;
use super::natives::Natives;
use crate::input::Input;
use crate::ir::{Class, Const, Flag, Machine, Program, Qual, Ty};
use crate::origin::Origin;
use crate::refusal::{Gathered, Reason, Refusal, Refusals};
use visual::semantic::{Animation, PartId};

/// The states the engine's machine has of its own.
const TAKEN: [&str; 2] = ["Start", "End"];

/// Give each state machine of the documents to the classes that build it.
pub(super) fn gather(
    input: &Input<'_>,
    natives: &Natives,
    family: &Family<'_>,
    program: &mut Program,
    found: &mut Gathered,
) -> Result<(), Refusals> {
    for authoring in input.documents() {
        let doc = Doc::new(authoring, natives);
        for content in &doc.symbols().contents {
            let Some(held) = content.animation() else {
                continue;
            };
            let source = Source {
                doc,
                held,
                origin: Origin::declaration(authoring.id(), content.id),
            };
            found.keep(source.place(family, program))?;
        }
    }
    Ok(())
}

struct Source<'a> {
    doc: Doc<'a>,
    held: &'a Animation,
    origin: Origin,
}

impl Source<'_> {
    fn refuse(&self, part: u32, why: &'static str) -> Refusal {
        let reason = Reason::Animation { why, part };
        Refusal::at(reason, self.origin.clone())
    }

    /// The variable of `class` that is the parameter `id`, named `name`.
    fn flag(
        &self,
        class: &Class,
        (id, name, start): (PartId, &str, bool),
    ) -> Result<Flag, Refusal> {
        let found = class.members.iter().find(|member| member.name == name);
        let why = "The class has no boolean variable with the name of this parameter.";
        let member = found.filter(|member| member.ty == Ty::Bool);
        let member = member.ok_or_else(|| self.refuse(id.0, why))?;
        if member.init != Const::Bool(start) {
            let why =
                "The parameter and the variable of its name do not start with the same value.";
            return Err(self.refuse(id.0, why));
        }
        Ok(Flag {
            id,
            name: String::from(name),
            member: member.id,
        })
    }

    /// The class it names, and what it is built of there.
    fn built(&self, program: &mut Program) -> Result<(Qual, Machine), Refusal> {
        let why = "Choose the class that builds the machine.";
        let named = self.held.class.ok_or_else(|| self.refuse(0, why))?;
        if self.held.player.is_empty() {
            let why =
                "Say where the AnimationPlayer with the clips is, from an instance of the class.";
            return Err(self.refuse(0, why));
        }
        let taken = self.held.states.iter();
        let mut taken = taken.filter(|state| TAKEN.contains(&&*state.name));
        if let Some(state) = taken.next() {
            let why = "The engine has states of its own named Start and End. Rename this one.";
            return Err(self.refuse(state.id.0, why));
        }
        let id = self.doc.qual(named);
        let site = program.sites.intern(self.origin.clone());
        let gone = "The class that builds the machine is gone.";
        let class = program.class(id).ok_or_else(|| self.refuse(0, gone))?;
        if !class.engine.is_empty() && !class.engine.iter().any(|name| name == "Node") {
            let why = "Only a class that is a node can build a machine: the tree is its child.";
            return Err(self.refuse(0, why));
        }
        let parameters = self.held.parameters.iter();
        let flags = parameters.map(|held| self.flag(class, (held.id, &held.name, held.start)));
        let machine = Machine {
            player: String::from(&*self.held.player),
            states: self.held.states.clone(),
            entry: self.held.entry,
            transitions: self.held.transitions.clone(),
            flags: flags.collect::<Result<_, _>>()?,
            site,
        };
        Ok((id, machine))
    }

    fn place(&self, family: &Family<'_>, program: &mut Program) -> Result<(), Refusal> {
        let (class, machine) = self.built(program)?;
        let built = program.built().map(|held| held.id);
        let heirs = built.filter(|held| family.lineage(*held).contains(&class));
        let heirs: Vec<Qual> = heirs.collect();
        for target in heirs {
            let held = program.classes.iter_mut().find(|held| held.id == target);
            let held = held.ok_or(Refusal::internal("a machine without its class"))?;
            if held.machine.is_some() {
                let why =
                    "A class builds one machine: it or a class it inherits from already has one.";
                return Err(self.refuse(0, why));
            }
            held.machine = Some(Box::new(machine.clone()));
        }
        Ok(())
    }
}
