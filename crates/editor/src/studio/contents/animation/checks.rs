//! What a state machine lacks, at the part that lacks it, and the variables of
//! its class that can be its parameters. The compiler refuses the same; these
//! say it in the panel before anything is compiled.

use visual::graph::{DataType, Literal, SymbolId};
use visual::semantic::{Animation, AnimationCondition, AnimationFault, PartId, Scope, Symbols};

/// A boolean variable of a class, with what an instance of it starts with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Flag {
    pub name: Box<str>,
    pub start: bool,
}

/// Something wrong with a part of a machine, or with the machine itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Issue {
    pub part: Option<PartId>,
    pub why: &'static str,
}

/// The states the engine's machine has of its own.
const TAKEN: [&str; 2] = ["Start", "End"];

/// The boolean variables instances of `class` have, its own and inherited.
pub fn flags(symbols: &Symbols, class: SymbolId) -> Vec<Flag> {
    let lineage: Vec<SymbolId> = symbols.lineage(class).collect();
    let declared = symbols.variables.iter();
    let declared = declared.filter(|held| match held.scope {
        Scope::Class(owner) => lineage.contains(&owner),
        Scope::Member | Scope::Local(_) => false,
    });
    let declared = declared.map(|held| (held.id, &*held.name));
    let mut found: Vec<Flag> = Vec::new();
    for (id, name) in declared.chain(symbols.inherited_variables(class)) {
        if symbols.variable_type(id) != Some(DataType::Boolean)
            || found.iter().any(|flag| &*flag.name == name)
        {
            continue;
        }
        let start = matches!(symbols.start(class, id), Some(Literal::Boolean(true)));
        found.push(Flag {
            name: name.into(),
            start,
        });
    }
    found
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

/// Everything wrong with `machine`, the machine's own first.
pub fn issues(symbols: &Symbols, machine: &Animation) -> Vec<Issue> {
    let mut found = Vec::new();
    bound(symbols, machine, &mut found);
    let mut say = |part, why| {
        let part = Some(part);
        found.push(Issue { part, why });
    };
    for fault in machine.faults() {
        match fault {
            AnimationFault::Clip(state) => say(state, "This state has no clip."),
            AnimationFault::Source(held) => say(held, "It leads from a state that is gone."),
            AnimationFault::Target(held) => say(held, "It leads to a state that is gone."),
            AnimationFault::Parameter(held) => {
                say(held, "It waits for a parameter that is gone.");
            }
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
            match flags.iter().find(|flag| flag.name == parameter.name) {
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
    }
    found
}

/// The name of the state `id`, as a transition says it.
pub fn state_name(machine: &Animation, id: PartId) -> &str {
    machine
        .state(id)
        .map_or("removed state", |state| &*state.name)
}

/// What a transition with `condition` waits for.
pub fn when_label(machine: &Animation, condition: AnimationCondition) -> &str {
    match condition {
        AnimationCondition::AtEnd => "clip end",
        AnimationCondition::Parameter(id) => machine
            .parameter(id)
            .map_or("removed parameter", |held| &*held.name),
    }
}

/// What the part `id` is called.
pub fn part_label(machine: &Animation, id: PartId) -> Option<String> {
    if let Some(state) = machine.state(id) {
        return Some(state.name.to_string());
    }
    if let Some(held) = machine.transition(id) {
        let from = state_name(machine, held.from);
        return Some([from, " → ", state_name(machine, held.to)].concat());
    }
    let parameter = machine.parameter(id)?;
    Some(parameter.name.to_string())
}
