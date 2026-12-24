//! At each step: the parameters of the tree are given the values of the
//! variables of their names, the root motion variables what the tree moved and
//! turned when it last advanced, which is once per idle step, and then the
//! curves and notifies of that advance.

use super::super::names::Names;
use super::super::ty;
use super::super::writer::Writer;
use super::{TREE, compared, marks, motion};
use crate::emit::imports::Need;
use crate::ir::{Class, Fed, Machine, Qual};
use visual::semantic::{AnimationCondition, AnimationMotion, BlendAxes, LayerWeight, PartId};

/// A parameter of the engine's tree and what it is given.
type Given = (String, String);

fn variable(machine: &Machine, id: PartId) -> Option<&Fed> {
    machine.parameters.iter().find(|held| held.id == id)
}

/// The value of the variable of a parameter, a number always with a fraction.
fn value_of(names: &Names<'_>, class: &Class, fed: &Fed) -> String {
    let field = ["held.", &names.member(class.id, fed.member)].concat();
    if fed.whole {
        ["(", &field, " as f64)"].concat()
    } else {
        field
    }
}

/// Where the blend space of `motion` is placed by its parameters.
fn position(
    names: &Names<'_>,
    (class, machine): (&Class, &Machine),
    path: &[&str],
    motion: &AnimationMotion,
) -> Option<Given> {
    let space = motion.space()?;
    let read = |id: Option<PartId>| {
        let held = variable(machine, id?)?;
        Some(value_of(names, class, held))
    };
    let value = match space.axes {
        BlendAxes::One(x) => [&read(x)?, ".to_variant()"].concat(),
        BlendAxes::Two([x, y]) => [
            "godot::builtin::Vector2::new(",
            &read(x)?,
            " as f32, ",
            &read(y)?,
            " as f32).to_variant()",
        ]
        .concat(),
    };
    Some(([path.concat().as_str(), "/blend_position"].concat(), value))
}

/// Everything the tree of `class` is given at each step.
fn given(names: &Names<'_>, class: &Class, machine: &Machine) -> Vec<Given> {
    // With layers the state machine is a node of the tree.
    let states = [motion::STATES, "/"].concat();
    let states = if machine.layers.is_empty() {
        ""
    } else {
        &states
    };
    let read = |fed: &Fed| value_of(names, class, fed);
    let mut found = Vec::new();
    for held in machine.parameters.iter().filter(|held| !held.number) {
        let path = ["parameters/", states, "conditions/", &held.name].concat();
        let value = [&read(held), ".to_variant()"].concat();
        found.push((path, value));
    }
    for held in &machine.transitions {
        let AnimationCondition::Compare {
            parameter,
            comparison,
            against,
        } = held.condition
        else {
            continue;
        };
        let Some(number) = variable(machine, parameter) else {
            continue;
        };
        let path = ["parameters/", states, "conditions/", &compared(held.id)].concat();
        let value = [
            "(",
            &read(number),
            " ",
            comparison.operator(),
            " ",
            &ty::float(against.get()),
            ").to_variant()",
        ];
        found.push((path, value.concat()));
    }
    for state in &machine.states {
        let path = ["parameters/", states, &state.name];
        found.extend(position(names, (class, machine), &path, &state.motion));
    }
    for layer in &machine.layers {
        let path = ["parameters/layer", &layer.id.0.to_string()];
        found.extend(position(names, (class, machine), &path, &layer.motion));
        if let LayerWeight::Parameter(id) = layer.weight
            && let Some(held) = variable(machine, id)
        {
            let value = [&read(held), ".clamp(0.0, 1.0).to_variant()"].concat();
            found.push((motion::amount(layer), value));
        }
    }
    found
}

/// The variables the root motion is written to, with what reads each.
fn moved(machine: &Machine) -> impl Iterator<Item = (&'static str, Qual)> {
    let root = machine.root.iter();
    root.flat_map(|root| {
        let position = root.position.map(|held| ("get_root_motion_position", held));
        let rotation = root.rotation.map(|held| ("get_root_motion_rotation", held));
        position.into_iter().chain(rotation)
    })
}

/// Whether the tree of `class` has something to give or take at each step.
pub(in crate::emit) fn is_fed(class: &Class) -> bool {
    class.machine.as_ref().is_some_and(|held| {
        let numbered = held.states.iter().map(|state| &state.motion);
        let numbered = numbered.chain(held.layers.iter().map(|layer| &layer.motion));
        let placed = { numbered }.any(|motion| motion.space().is_some());
        let weighed = held.layers.iter();
        let weighed = { weighed }.any(|layer| matches!(layer.weight, LayerWeight::Parameter(_)));
        let flags = held.parameters.iter().any(|held| !held.number);
        let compares = held.transitions.iter();
        let compares =
            { compares }.any(|held| matches!(held.condition, AnimationCondition::Compare { .. }));
        let marked = !held.notifies.is_empty() || !held.curves.is_empty();
        flags || compares || placed || weighed || marked || moved(held).next().is_some()
    })
}

/// The lines of a step of the tree of `class`.
pub(in crate::emit) fn feed(w: &mut Writer, names: &Names<'_>, class: &Class) {
    let Some(machine) = class.machine.as_ref().filter(|_| is_fed(class)) else {
        return;
    };
    w.require(Need::Support);
    let given = given(names, class, machine);
    if given.is_empty() {
        w.line(&["let fed = this.bind().", TREE, ".clone();"].concat());
        w.open("if let Some(tree) = fed {");
    } else {
        w.open("let fed = {");
        w.line("let held = this.bind();");
        let values: Vec<&str> = given.iter().map(|(_, value)| value.as_str()).collect();
        let tree = [
            "held.",
            TREE,
            ".clone().map(|tree| (tree, [",
            &values.join(", "),
            "]))",
        ];
        w.line(&tree.concat());
        w.close("};");
        w.open("if let Some((mut tree, values)) = fed {");
    }
    for (read, member) in moved(machine) {
        let field = names.member(class.id, member);
        w.line(&["let moved = tree.", read, "();"].concat());
        w.line(&["this.clone().bind_mut().", &field, " = moved;"].concat());
    }
    if !given.is_empty() {
        let paths = given.iter();
        let paths = paths.map(|(path, _)| ["support::name(", &ty::quoted(path), ")"].concat());
        let paths: Vec<String> = paths.collect();
        let each = ["for (name, value) in [", &paths.join(", "), "]"];
        w.open(&[&each.concat(), ".iter().zip(values) {"].concat());
        w.line("tree.set(name, &value);");
        w.close("}");
    }
    marks::feed(w, names, class, machine);
    w.close("}");
}
