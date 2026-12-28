//! State machines of animations: which classes build each, and which of their
//! variables each parameter and the root motion are.
//!
//! A machine names its class and the way to the player with its clips. The
//! class and its heirs build it. A parameter is the variable of the class that
//! has its name, boolean or float as the parameter is, so logic sets it with
//! the node that sets any variable; a curve is the float variable of its name
//! and the root motion is written to the variables it names, so logic reads
//! them with the node that reads any. A notify is the signal of the class that
//! has its name and takes nothing, so logic hears it as it hears any signal. A
//! name that is none is refused here.

use super::doc::Doc;
use super::family::Family;
use super::natives::Natives;
use crate::input::Input;
use crate::ir::{
    Class, Const, Curved, Fed, Machine, Member, Program, Qual, Root, SignalId, Told, Ty,
};
use crate::origin::Origin;
use crate::refusal::{Gathered, Reason, Refusal, Refusals};
use visual::graph::Builtin;
use visual::semantic::{Animation, AnimationParameter, ParameterValue, PartId};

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

    /// The variable of `class` that the parameter `held` is.
    fn fed(&self, class: &Class, held: &AnimationParameter) -> Result<Fed, Refusal> {
        let (number, ty, why) = match held.start {
            ParameterValue::Flag(_) => (
                false,
                Ty::Bool,
                "The class has no boolean variable with the name of this parameter.",
            ),
            ParameterValue::Number(_) => (
                true,
                Ty::Float,
                "The class has no float or integer variable with the name of this parameter.",
            ),
        };
        let member = named(class, &held.name)
            .filter(|member| member.ty == ty || (number && member.ty == Ty::Int));
        let member = member.ok_or_else(|| self.refuse(held.id.0, why))?;
        let same = match (held.start, &member.init) {
            (ParameterValue::Flag(start), Const::Bool(init)) => start == *init,
            (ParameterValue::Number(start), Const::Float(init)) => start.get() == *init,
            (ParameterValue::Number(start), Const::Int(init)) => start.get() == *init as f64,
            _ => false,
        };
        if !same {
            let why =
                "The parameter and the variable of its name do not start with the same value.";
            return Err(self.refuse(held.id.0, why));
        }
        Ok(Fed {
            id: held.id,
            name: String::from(&*held.name),
            member: member.id,
            number,
            whole: member.ty == Ty::Int,
        })
    }

    fn root(&self, class: &Class) -> Result<Option<Root>, Refusal> {
        let held = &self.held.root;
        let variables = !held.position.is_empty() || !held.rotation.is_empty();
        if held.track.is_empty() {
            let why = "Say which track is the root motion before giving it to a variable.";
            return if variables {
                Err(self.refuse(0, why))
            } else {
                Ok(None)
            };
        }
        let given = |name: &str, of: Builtin, why: &'static str| {
            if name.is_empty() {
                return Ok(None);
            }
            let member = named(class, name).filter(|member| member.ty == Ty::Builtin(of));
            let member = member.ok_or_else(|| self.refuse(0, why))?;
            Ok(Some(member.id))
        };
        let why = "The class has no Vector3 variable with the name given for the root motion.";
        let position = given(&held.position, Builtin::Vector3, why)?;
        let why = "The class has no Quaternion variable with the name given for the root turn.";
        let rotation = given(&held.rotation, Builtin::Quaternion, why)?;
        Ok(Some(Root {
            track: String::from(&*held.track),
            position,
            rotation,
        }))
    }

    /// That the part plays the clip a notify or curve is on. What is refused is
    /// told at the state or layer.
    fn marked(&self, part: PartId, clip: &str) -> Result<(), Refusal> {
        let why = "A notify or curve is of a clip that this state or layer does not play.";
        let played = self.held.plays(part, clip);
        played.then_some(()).ok_or_else(|| self.refuse(part.0, why))
    }

    fn notifies(
        &self,
        (program, family): (&Program, &Family<'_>),
        class: Qual,
    ) -> Result<Vec<Told>, Refusal> {
        let signal = |name: &str| {
            family.lineage(class).into_iter().find_map(|owner| {
                let held = program.class(owner)?.signals.iter();
                let mut held = held.filter(|held| held.name == name && held.params.is_empty());
                held.next().map(|held| SignalId { owner, id: held.id })
            })
        };
        let found = self.held.notifies.iter().map(|held| {
            self.marked(held.part, &held.clip)?;
            let why = "The class has no signal without parameters with the name of a notify of this state or layer.";
            let signal = signal(&held.name).ok_or_else(|| self.refuse(held.part.0, why))?;
            Ok(Told {
                part: held.part,
                clip: String::from(&*held.clip),
                time: held.time.get(),
                signal,
            })
        });
        found.collect()
    }

    fn curves(&self, class: &Class) -> Result<Vec<Curved>, Refusal> {
        let found = self.held.curves.iter().map(|held| {
            self.marked(held.part, &held.clip)?;
            let why =
                "The class has no float variable with the name of a curve of this state or layer.";
            let member = named(class, &held.name).filter(|member| member.ty == Ty::Float);
            let member = member.ok_or_else(|| self.refuse(held.part.0, why))?;
            let keys = held.keys.iter();
            Ok(Curved {
                part: held.part,
                clip: String::from(&*held.clip),
                name: String::from(&*held.name),
                keys: keys.map(|key| (key.time.get(), key.value.get())).collect(),
                member: member.id,
            })
        });
        found.collect()
    }

    /// The class it names, and what it is built of there.
    fn built(
        &self,
        family: &Family<'_>,
        program: &mut Program,
    ) -> Result<(Qual, Machine), Refusal> {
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
        let notifies = self.notifies((&*program, family), id)?;
        if !class.engine.is_empty() && !class.engine.iter().any(|name| name == "Node") {
            let why = "Only a class that is a node can build a machine: the tree is its child.";
            return Err(self.refuse(0, why));
        }
        let parameters = self.held.parameters.iter();
        let parameters = parameters.map(|held| self.fed(class, held));
        let machine = Machine {
            player: String::from(&*self.held.player),
            clock: self.held.clock,
            speed_parameter: self.held.speed_parameter,
            states: self.held.states.clone(),
            entry: self.held.entry,
            transitions: self.held.transitions.clone(),
            layers: self.held.layers.clone(),
            parameters: parameters.collect::<Result<_, _>>()?,
            notifies,
            curves: self.curves(class)?,
            root: self.root(class)?,
            site,
        };
        Ok((id, machine))
    }

    fn place(&self, family: &Family<'_>, program: &mut Program) -> Result<(), Refusal> {
        let (class, machine) = self.built(family, program)?;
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

fn named<'a>(class: &'a Class, name: &str) -> Option<&'a Member> {
    class.members.iter().find(|member| member.name == name)
}
