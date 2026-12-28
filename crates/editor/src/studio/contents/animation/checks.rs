//! What a state machine lacks, at the part that lacks it, and the variables of
//! its class that can be its parameters. The compiler refuses the same; these
//! say it in the panel before anything is compiled.

use visual::graph::{Builtin, DataType, Float, Literal, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationFault, AnimationMotion, ParameterValue, PartId, Scope,
    Symbols,
};

/// A variable of a class that can be a parameter, with what an instance of it
/// starts with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Flag {
    pub name: Box<str>,
    pub start: ParameterValue,
    /// An integer: it can be a number parameter, not the variable of a curve.
    pub whole: bool,
}

/// Something wrong with a part of a machine, or with the machine itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Issue {
    pub part: Option<PartId>,
    pub why: &'static str,
}

/// The states the engine's machine has of its own.
const TAKEN: [&str; 2] = ["Start", "End"];

/// The variables instances of `class` have, its own and inherited.
fn variables(symbols: &Symbols, class: SymbolId) -> Vec<(SymbolId, &str)> {
    let lineage: Vec<SymbolId> = symbols.lineage(class).collect();
    let declared = symbols.variables.iter();
    let declared = declared.filter(|held| match held.scope {
        Scope::Class(owner) => lineage.contains(&owner),
        Scope::Member | Scope::Local(_) => false,
    });
    let declared = declared.map(|held| (held.id, &*held.name));
    let mut found: Vec<(SymbolId, &str)> = Vec::new();
    for (id, name) in declared.chain(symbols.inherited_variables(class)) {
        if !found.iter().any(|(_, held)| *held == name) {
            found.push((id, name));
        }
    }
    found
}

/// The boolean, float and integer variables of `class`.
pub fn flags(symbols: &Symbols, class: SymbolId) -> Vec<Flag> {
    let found = variables(symbols, class).into_iter();
    let found = found.filter_map(|(id, name)| {
        let start = symbols.start(class, id);
        let ty = symbols.variable_type(id)?;
        let start = match ty {
            DataType::Boolean => {
                ParameterValue::Flag(matches!(start, Some(Literal::Boolean(true))))
            }
            DataType::Float => ParameterValue::Number(match start {
                Some(Literal::Float(held)) => *held,
                _ => Default::default(),
            }),
            DataType::Integer => ParameterValue::Number(match start {
                Some(Literal::Integer(held)) => Float::new(*held as f64)?,
                _ => Default::default(),
            }),
            _ => return None,
        };
        Some(Flag {
            name: name.into(),
            start,
            whole: ty == DataType::Integer,
        })
    });
    found.collect()
}

/// What the class and the player of `machine` lack.
fn bound(symbols: &Symbols, machine: &Animation, found: &mut Vec<Issue>) {
    let mut say = |why| found.push(Issue { part: None, why });
    match machine.class {
        None => say("Choose the class that builds the machine."),
        Some(class) if symbols.class(class).is_none() => {
            say("The class that builds the machine is gone.");
        }
        Some(class) => {
            let engine = symbols.engine_lineage(class);
            if !engine.is_empty() && !engine.contains(&"Node") {
                say("Only a class that is a node can build a machine: the tree is its child.");
            }
        }
    }
    if machine.player.is_empty() {
        say("Say where the AnimationPlayer with the clips is, from an instance of the class.");
    }
}

/// What the root motion names that the class does not have.
fn rooted(symbols: &Symbols, machine: &Animation, found: &mut Vec<Issue>) {
    let mut say = |why| found.push(Issue { part: None, why });
    let root = &machine.root;
    let named = [
        (
            &root.position,
            Builtin::Vector3,
            "The class has no Vector3 variable with the name given for the root motion.",
        ),
        (
            &root.rotation,
            Builtin::Quaternion,
            "The class has no Quaternion variable with the name given for the root turn.",
        ),
    ];
    if root.track.is_empty() {
        if named.iter().any(|(name, ..)| !name.is_empty()) {
            say("Say which track is the root motion before giving it to a variable.");
        }
        return;
    }
    let Some(class) = machine.class else {
        return;
    };
    let held = variables(symbols, class);
    for (name, of, why) in named {
        let fits = held.iter().any(|(id, held)| {
            *held == &**name && symbols.variable_type(*id) == Some(DataType::Builtin(of))
        });
        if !name.is_empty() && !fits {
            say(why);
        }
    }
}

/// Why the state or layer `part` has nothing to play.
fn silent(machine: &Animation, part: PartId) -> &'static str {
    match machine.motion(part) {
        Some(AnimationMotion::Space(_)) => {
            "The blend space lacks points or clips: one point on a line, three that are not in a line on a plane, each with a clip."
        }
        _ if machine.layer(part).is_some() => "This layer has no clip.",
        _ => "This state has no clip.",
    }
}

/// Why the part `part` lacks a parameter.
fn unfed(machine: &Animation, part: PartId) -> &'static str {
    let Some(held) = machine.transition(part) else {
        return "It needs a number parameter that is not chosen, is gone or is a flag.";
    };
    let number = |id| {
        let held = machine.parameter(id);
        held.map(|held| matches!(held.start, ParameterValue::Number(_)))
    };
    let mut named = held.when.iter().filter_map(|term| term.parameter());
    let broken = named.find(|(id, wanted)| number(*id) != Some(*wanted));
    match broken {
        Some((id, false)) if machine.parameter(id).is_some() => {
            "It waits for a parameter that is a number, not a flag."
        }
        Some((id, true)) if machine.parameter(id).is_some() => {
            "It compares a parameter that is a flag, not a number."
        }
        _ => "It waits for a parameter that is gone.",
    }
}

/// Everything wrong with `machine`, the machine's own first.
pub fn issues(symbols: &Symbols, machine: &Animation) -> Vec<Issue> {
    let mut found = Vec::new();
    bound(symbols, machine, &mut found);
    rooted(symbols, machine, &mut found);
    let faults = machine.faults();
    if faults.contains(&AnimationFault::Pace) {
        let why = "The speed parameter of the machine is gone or is a flag.";
        found.push(Issue { part: None, why });
    }
    let mut say = |part: PartId, why| {
        found.push(Issue {
            part: Some(part),
            why,
        });
    };
    for fault in faults {
        match fault {
            AnimationFault::Clip(part) => say(part, silent(machine, part)),
            AnimationFault::Source(held) => say(held, "It leads from a state that is gone."),
            AnimationFault::Target(held) => say(held, "It leads to a state that is gone."),
            AnimationFault::Pace => {}
            AnimationFault::Parameter(part) => say(part, unfed(machine, part)),
            AnimationFault::Mark(part) => say(
                part,
                "A notify or curve here is on a clip that this no longer plays.",
            ),
            AnimationFault::Nowhere(held) => say(
                held,
                "Its alias stands for no state that it could leave from.",
            ),
            AnimationFault::Repeated(held) => say(
                held,
                "Another transition already joins these states: the engine keeps one from a state to another.",
            ),
        }
    }
    for state in &machine.states {
        if TAKEN.contains(&&*state.name) {
            let why = "The engine has states of its own named Start and End. Rename this one.";
            say(state.id, why);
        }
    }
    let class = machine
        .class
        .filter(|class| symbols.class(*class).is_some());
    if let Some(class) = class {
        let flags = flags(symbols, class);
        for parameter in &machine.parameters {
            let number = matches!(parameter.start, ParameterValue::Number(_));
            let fits = |flag: &&Flag| {
                flag.name == parameter.name
                    && number == matches!(flag.start, ParameterValue::Number(_))
            };
            match flags.iter().find(fits) {
                None if number => say(
                    parameter.id,
                    "The class has no float or integer variable with the name of this parameter.",
                ),
                None => say(
                    parameter.id,
                    "The class has no boolean variable with the name of this parameter.",
                ),
                Some(flag) if flag.start != parameter.start => say(
                    parameter.id,
                    "The parameter and the variable of its name do not start with the same value.",
                ),
                Some(_) => {}
            }
        }
        let heard = heard(symbols, class);
        for held in &machine.notifies {
            if heard
                .as_ref()
                .is_some_and(|heard| !heard.contains(&&*held.name))
            {
                say(
                    held.part,
                    "The class has no signal without parameters with the name of a notify here.",
                );
            }
        }
        for held in &machine.curves {
            let fits = |flag: &Flag| {
                flag.name == held.name
                    && !flag.whole
                    && matches!(flag.start, ParameterValue::Number(_))
            };
            if !flags.iter().any(fits) {
                say(
                    held.part,
                    "The class has no float variable with the name of a curve here.",
                );
            }
        }
    }
    found
}

/// The signals without parameters of `class`, its own and inherited; none when
/// a class it inherits is not of this document and so cannot be read here.
fn heard(symbols: &Symbols, class: SymbolId) -> Option<Vec<&str>> {
    let lineage: Vec<SymbolId> = symbols.lineage(class).collect();
    if lineage.iter().any(|held| symbols.class(*held).is_none()) {
        return None;
    }
    let signals = symbols.signals.iter().filter(|held| {
        held.parameters.is_empty() && held.owner.is_some_and(|owner| lineage.contains(&owner))
    });
    Some(signals.map(|held| &*held.name).collect())
}

/// The name of the state `id`, as a transition says it.
pub fn state_name(machine: &Animation, id: PartId) -> &str {
    machine
        .state(id)
        .map_or("removed state", |state| &*state.name)
}

/// What a transition waiting for all of `when` waits for.
pub fn when_label(machine: &Animation, when: &[AnimationCondition]) -> String {
    let each: Vec<String> = when.iter().map(|term| term_label(machine, *term)).collect();
    each.join(" and ")
}

fn term_label(machine: &Animation, condition: AnimationCondition) -> String {
    let name = |id| {
        let held = machine.parameter(id);
        held.map_or("removed parameter", |held| &*held.name)
    };
    match condition {
        AnimationCondition::AtEnd => String::from("clip end"),
        AnimationCondition::Parameter(id) => String::from(name(id)),
        AnimationCondition::Not(id) => ["not ", name(id)].concat(),
        AnimationCondition::Compare {
            parameter,
            comparison,
            against,
        } => {
            let against = against.get().to_string();
            [name(parameter), " ", comparison.operator(), " ", &against].concat()
        }
    }
}

/// What the part `id` is called.
pub fn part_label(machine: &Animation, id: PartId) -> Option<String> {
    if let Some(state) = machine.state(id) {
        return Some(state.name.to_string());
    }
    if let Some(held) = machine.layer(id) {
        return Some(held.name.to_string());
    }
    if let Some(held) = machine.transition(id) {
        let from = state_name(machine, held.from);
        return Some([from, " → ", state_name(machine, held.to)].concat());
    }
    let parameter = machine.parameter(id)?;
    Some(parameter.name.to_string())
}
