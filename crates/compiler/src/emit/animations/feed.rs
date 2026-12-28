//! At each step: the parameters of the tree are given the values of the
//! variables of their names, the root motion variables what the tree moved and
//! turned when it last advanced, and then the curves and notifies of that
//! advance, or no movement and nothing told when there was none. A machine of
//! the idle step is advanced by the engine, once per idle
//! step, after its instance. One of the physics step is advanced here, between
//! the parameters and what is read of it, so none of that is a step late. The
//! place of a blend space with a smoothed axis is moved towards its variables
//! from where the tree has it, so the tree is the only keeper of it.

use super::super::names::Names;
use super::super::ty;
use super::super::writer::Writer;
use super::{TREE, applied, marks, motion, pace, waits};
use crate::emit::imports::Need;
use crate::ir::{Class, Fed, Machine, Qual};
use visual::graph::Float;
use visual::semantic::{AnimationMotion, BlendAxes, Clock, LayerWeight, PartId};

const VECTOR: &str = "godot::builtin::Vector2";

/// A parameter of the engine's tree and what it is given.
type Given = (String, String);

/// Where a blend space is placed: each axis it has, with the value of its
/// variable and the smoothing of the axis in seconds.
struct Placed {
    path: String,
    axes: Vec<(String, f64)>,
}

impl Placed {
    fn is_eased(&self) -> bool {
        self.axes.iter().any(|(_, smoothing)| *smoothing > 0.0)
    }

    /// The value the engine takes, of the axes as `read` writes them.
    fn value(&self, read: impl Fn(&str) -> String) -> String {
        let axes: Vec<String> = self.axes.iter().map(|(held, _)| read(held)).collect();
        match &axes[..] {
            [x] => [x, ".to_variant()"].concat(),
            _ => [
                VECTOR,
                "::new(",
                &axes.join(" as f32, "),
                " as f32).to_variant()",
            ]
            .concat(),
        }
    }
}

pub(super) fn variable(machine: &Machine, id: PartId) -> Option<&Fed> {
    machine.parameters.iter().find(|held| held.id == id)
}

/// The value of the variable of a parameter, a number always with a fraction.
pub(super) fn value_of(names: &Names<'_>, class: &Class, fed: &Fed) -> String {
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
    path: &str,
    motion: &AnimationMotion,
) -> Option<Placed> {
    let space = motion.space()?;
    let read = |id: Option<PartId>| {
        let held = variable(machine, id?)?;
        Some(value_of(names, class, held))
    };
    let count = match space.axes {
        BlendAxes::One(_) => 1,
        BlendAxes::Two(_) => 2,
    };
    let axes = space.axes.parameters().into_iter().zip(space.axis);
    let axes = axes.take(count);
    let axes = axes.map(|(id, axis)| Some((read(id)?, axis.smoothing.get())));
    Some(Placed {
        path: [path, "/blend_position"].concat(),
        axes: axes.collect::<Option<_>>()?,
    })
}

/// Where every blend space of the tree is placed.
fn placed(names: &Names<'_>, class: &Class, machine: &Machine) -> Vec<Placed> {
    let mut found = Vec::new();
    for state in &machine.states {
        let path = pace::played_path(machine, state);
        found.extend(position(names, (class, machine), &path, &state.motion));
    }
    for layer in &machine.layers {
        let path = ["parameters/layer", &layer.id.0.to_string()].concat();
        found.extend(position(names, (class, machine), &path, &layer.motion));
    }
    found
}

/// The speeds that parameters move: of each state the size of what it says
/// times its parameter, and that of the whole machine. Which way a state plays
/// its clips at its own speed is in the play mode of its nodes.
fn paces(names: &Names<'_>, class: &Class, machine: &Machine) -> Vec<Given> {
    let speed = |id: Option<PartId>, times: Float| {
        let value = value_of(names, class, variable(machine, id?)?);
        let value = if times.get().abs() == 1.0 {
            value
        } else {
            ["(", &value, " * ", &ty::float(times.get().abs()), ")"].concat()
        };
        Some([&value, ".to_variant()"].concat())
    };
    let states = machine.states.iter().filter_map(|state| {
        let value = speed(state.speed_parameter, state.speed)?;
        Some((pace::scale_path(machine, state), value))
    });
    let whole = speed(machine.speed_parameter, Float::ONE);
    let whole = whole.map(|value| (String::from(pace::WHOLE), value));
    states.chain(whole).collect()
}

/// Everything the tree of `class` is given as it is at each step.
fn given(names: &Names<'_>, class: &Class, machine: &Machine) -> Vec<Given> {
    let states = pace::states_path(machine);
    let read = |fed: &Fed| value_of(names, class, fed);
    let mut found = Vec::new();
    for held in machine.parameters.iter().filter(|held| !held.number) {
        let path = ["parameters/", &states, "conditions/", &held.name].concat();
        let value = [&read(held), ".to_variant()"].concat();
        found.push((path, value));
    }
    for held in &machine.transitions {
        if let Some(value) = waits::answer(names, (class, machine), held) {
            let name = waits::own(held.id);
            let path = ["parameters/", &states, "conditions/", &name].concat();
            found.push((path, value));
        }
    }
    found.extend(paces(names, class, machine));
    let spaces = placed(names, class, machine).into_iter();
    for held in spaces.filter(|held| !held.is_eased()) {
        let value = held.value(str::to_owned);
        found.push((held.path, value));
    }
    for layer in &machine.layers {
        if let LayerWeight::Parameter(id) = layer.weight
            && let Some(held) = variable(machine, id)
        {
            let value = [&read(held), ".clamp(0.0, 1.0).to_variant()"].concat();
            found.push((motion::amount(layer), value));
        }
    }
    found
}

/// The lines that put each smoothed blend space where its variables are when
/// the tree is made, so that it does not travel there from zero.
pub(super) fn start(w: &mut Writer, names: &Names<'_>, class: &Class, machine: &Machine) {
    let spaces = placed(names, class, machine).into_iter();
    for held in spaces.filter(Placed::is_eased) {
        w.open("{");
        w.open("let at = {");
        w.line("let held = this.bind();");
        w.line(&held.value(str::to_owned));
        w.close("};");
        w.line(&["tree.set(", &ty::quoted(&held.path), ", &at);"].concat());
        w.close("}");
    }
}

/// The part of the way to `goal` that a step covers, of an axis smoothed over
/// `smoothing` seconds.
fn share(smoothing: f64) -> String {
    ["-(-delta / ", &ty::float(smoothing), ").exp_m1()"].concat()
}

/// The lines that move the place of one smoothed space, whose goals are the
/// locals `goals`.
fn ease(w: &mut Writer, held: &Placed, goals: &[String]) {
    w.open("{");
    let name = ["support::name(", &ty::quoted(&held.path), ")"].concat();
    w.line(&["let name = ", &name, ";"].concat());
    match (goals, &held.axes[..]) {
        // A place the tree does not have yet, or that holds no number, is taken as it
        // is to be: eased from no number it would never have one again.
        ([goal], [(_, smoothing)]) => {
            let head = [
                "let at = tree.get(&name).try_to::<f64>().ok().filter(|now| now.is_finite()).map_or(",
                goal,
                ", |now| {",
            ];
            w.open(&head.concat());
            let step = ["now + (", goal, " - now) * ", &share(*smoothing)];
            w.line(&step.concat());
            w.close("});");
            w.line("tree.set(&name, &at.to_variant());");
        }
        ([x, y], [(_, first), (_, second)]) => {
            let goal = [
                "let goal = ",
                VECTOR,
                "::new(",
                x,
                " as f32, ",
                y,
                " as f32);",
            ];
            w.line(&goal.concat());
            let head = ["let at = tree.get(&name).try_to::<", VECTOR, ">()"];
            let held = ".ok().filter(|now| now.is_finite()).map_or(goal, |now| {";
            w.open(&[&head.concat(), held].concat());
            for (axis, smoothing) in [("x", *first), ("y", *second)] {
                let line = if smoothing > 0.0 {
                    [
                        "let ",
                        axis,
                        " = now.",
                        axis,
                        " + (goal.",
                        axis,
                        " - now.",
                        axis,
                        ") * ",
                        &share(smoothing),
                        " as f32;",
                    ]
                    .concat()
                } else {
                    ["let ", axis, " = goal.", axis, ";"].concat()
                };
                w.line(&line);
            }
            w.line(&[VECTOR, "::new(x, y)"].concat());
            w.close("});");
            w.line("tree.set(&name, &at.to_variant());");
        }
        _ => {}
    }
    w.close("}");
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

/// The step at which the tree of `class` has something to give or take, or is
/// to be advanced.
pub(in crate::emit) fn fed_at(class: &Class) -> Option<Clock> {
    let fed = class.machine.as_ref().filter(|held| {
        let numbered = held.states.iter().map(|state| &state.motion);
        let numbered = numbered.chain(held.layers.iter().map(|layer| &layer.motion));
        let placed = { numbered }.any(|motion| motion.space().is_some());
        let weighed = held.layers.iter();
        let weighed = { weighed }.any(|layer| matches!(layer.weight, LayerWeight::Parameter(_)));
        let flags = held.parameters.iter().any(|held| !held.number);
        let waits = held.transitions.iter().any(waits::computed);
        let paced = held.speed_parameter.is_some();
        let paced = paced
            || held
                .states
                .iter()
                .any(|state| state.speed_parameter.is_some());
        let told = flags || waits || placed || weighed || paced;
        told || held.clock == Clock::Physics || reads(held)
    });
    fed.map(|held| held.clock)
}

/// Whether the machine takes anything of its tree after an advance.
pub(super) fn reads(machine: &Machine) -> bool {
    let marked = !machine.notifies.is_empty() || !machine.curves.is_empty();
    marked || moved(machine).next().is_some()
}

/// The lines that write the root motion of the last advance to its variables,
/// or that nothing moved when `advanced` says there was none.
fn take_motion(w: &mut Writer, names: &Names<'_>, class: &Class, machine: &Machine) {
    if moved(machine).next().is_none() {
        return;
    }
    w.open("if advanced {");
    for (read, member) in moved(machine) {
        let field = names.member(class.id, member);
        w.line(&["let moved = tree.", read, "();"].concat());
        w.line(&["this.clone().bind_mut().", &field, " = moved;"].concat());
    }
    w.close("}");
    w.open("if !advanced {");
    for (read, member) in moved(machine) {
        let field = names.member(class.id, member);
        let still = if read == "get_root_motion_position" {
            "godot::builtin::Vector3::ZERO"
        } else {
            "godot::builtin::Quaternion::default()"
        };
        w.line(&["this.clone().bind_mut().", &field, " = ", still, ";"].concat());
    }
    w.close("}");
}

/// The lines of a step of the tree of `class`.
pub(in crate::emit) fn feed(w: &mut Writer, names: &Names<'_>, class: &Class) {
    let fed = class.machine.as_ref().zip(fed_at(class));
    let Some((machine, clock)) = fed else {
        return;
    };
    let physics = clock == Clock::Physics;
    let read_once = !physics && reads(machine);
    w.require(Need::Support);
    let given = given(names, class, machine);
    let eased = placed(names, class, machine).into_iter();
    let eased: Vec<Placed> = eased.filter(Placed::is_eased).collect();
    let axes = eased.iter().flat_map(|held| &held.axes);
    let goals: Vec<&str> = axes.map(|(value, _)| value.as_str()).collect();
    let locals: Vec<String> = (0..goals.len())
        .map(|at| ["goal", &at.to_string()].concat())
        .collect();
    if given.is_empty() && eased.is_empty() {
        w.line(&["let fed = this.bind().", TREE, ".clone();"].concat());
        let bound = if physics || read_once {
            "mut tree"
        } else {
            "tree"
        };
        w.open(&["if let Some(", bound, ") = fed {"].concat());
    } else {
        w.open("let fed = {");
        w.line("let held = this.bind();");
        let values: Vec<&str> = given.iter().map(|(_, value)| value.as_str()).collect();
        let mut taken = String::from("tree");
        let mut bound = String::from("mut tree");
        for (name, held) in [("values", &values), ("goals", &goals)] {
            if !held.is_empty() {
                taken = [&taken, ", [", &held.join(", "), "]"].concat();
                bound = [&bound, ", ", name].concat();
            }
        }
        let tree = ["held.", TREE, ".clone().map(|tree| (", &taken, "))"];
        w.line(&tree.concat());
        w.close("};");
        w.open(&["if let Some((", &bound, ")) = fed {"].concat());
    }
    if read_once {
        applied::taken(w);
        take_motion(w, names, class, machine);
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
    if !eased.is_empty() {
        let delta = if physics {
            "p1"
        } else {
            "tree.get_process_delta_time()"
        };
        w.line(&["let delta = ", delta, ";"].concat());
        w.line(&["let [", &locals.join(", "), "] = goals;"].concat());
        let mut rest = &locals[..];
        for held in &eased {
            let (own, after) = rest.split_at(held.axes.len().min(rest.len()));
            rest = after;
            ease(w, held, own);
        }
    }
    if physics {
        // The engine advances a manual tree even when it is not active.
        w.line("let advanced = tree.is_active();");
        w.open("if advanced {");
        w.line("tree.advance(p1);");
        // What heard the tree may have freed the instance.
        w.line("if !this.is_instance_valid() { return; }");
        w.close("}");
        take_motion(w, names, class, machine);
    }
    if !machine.notifies.is_empty() || !machine.curves.is_empty() {
        w.open("if advanced {");
        marks::feed(w, names, class, machine);
        w.close("}");
    }
    w.close("}");
}
