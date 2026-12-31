//! The engine's node of what a state or a layer plays, and the blend tree over
//! the states: a `Blend2` or an `Add2` for each layer, filtered to its tracks,
//! and the speed of the whole machine over them all.

use super::super::ty;
use super::super::writer::Writer;
use super::{CLIP, marks, pace};
use crate::ir::Machine;
use visual::semantic::{
    AnimationLayer, AnimationMotion, BlendAxes, BlendPoint, BlendSync, LayerWeight, PartId,
};

const TREE_ROOT: &str = "godot::classes::AnimationNodeBlendTree";
const LINE: &str = "godot::classes::AnimationNodeBlendSpace1D";
const PLANE: &str = "godot::classes::AnimationNodeBlendSpace2D";
const LINE_TYPES: &str = "godot::classes::animation_node_blend_space_1d";
const PLANE_TYPES: &str = "godot::classes::animation_node_blend_space_2d";
const REPLACE: &str = "godot::classes::AnimationNodeBlend2";
const ADD: &str = "godot::classes::AnimationNodeAdd2";
/// Plays a clip from its end to its start, so it starts there and ends at its
/// start, as the engine counts the end of what a node plays.
const BACKWARD: &str = "godot::classes::animation_node_animation::PlayMode::BACKWARD";

/// The name of the state machine in a blend tree over it.
pub(super) const STATES: &str = "states";

/// The parameter of the tree that says how much of `layer` is seen.
pub(super) fn amount(layer: &AnimationLayer) -> String {
    let held = if layer.additive {
        "/add_amount"
    } else {
        "/blend_amount"
    };
    ["parameters/blend", &layer.id.0.to_string(), held].concat()
}

/// The lines that make `local` the node of one clip.
fn clip(w: &mut Writer, local: &str, (clip, reversed): (&str, bool)) {
    w.line(&["let mut ", local, " = ", CLIP, "::new_gd();"].concat());
    w.line(&[local, ".set_animation(", &ty::quoted(clip), ");"].concat());
    if reversed {
        w.line(&[local, ".set_play_mode(", BACKWARD, ");"].concat());
    }
}

/// The expression of the variable of a number parameter, if it has one.
pub(super) type At<'a> = dyn Fn(PartId) -> Option<String> + 'a;

/// The name of the clip at a place among those of a motion.
pub(super) type Named<'a> = dyn Fn(usize, &str) -> String + 'a;

fn place(point: &BlendPoint, plane: bool, at: &At<'_>) -> String {
    let single = |bound: Option<PartId>, held: f64| match bound.and_then(at) {
        Some(variable) => variable,
        None => [&ty::float(held), " as f32"].concat(),
    };
    let [along, up] = point.bound;
    let x = single(along, point.x.get());
    if !plane {
        return x;
    }
    let y = single(up, point.y.get());
    ["godot::builtin::Vector2::new(", &x, ", ", &y, ")"].concat()
}

/// The lines that make `local` the node of `motion`, each clip of it by the
/// name that `named` gives for its place among them, played backwards when
/// `reversed`.
pub(super) fn node(
    w: &mut Writer,
    local: &str,
    (motion, reversed): (&AnimationMotion, bool),
    (named, from): (&Named<'_>, &At<'_>),
) {
    let space = match motion {
        AnimationMotion::Clip(held) => return clip(w, local, (&named(0, held), reversed)),
        AnimationMotion::Space(space) => space,
        // An alias is no node of the engine: it is told by who leaves from it.
        AnimationMotion::Alias(_) => return,
    };
    let plane = matches!(space.axes, BlendAxes::Two(_));
    let kind = if plane { PLANE } else { LINE };
    w.line(&["let mut ", local, " = ", kind, "::new_gd();"].concat());
    for (index, point) in space.points.iter().enumerate() {
        w.open("{");
        clip(w, "point", (&named(index, &point.clip), reversed));
        let at = place(point, plane, from);
        // The engine warns of a point without a name; its place among them is one.
        let name = index.to_string();
        let added = [local, ".add_blend_point_ex(&point, ", &at, ").name(\""];
        w.line(&[&added.concat(), &*name, "\").done();"].concat());
        w.close("}");
    }
    let mode = match space.sync {
        BlendSync::Off => return,
        BlendSync::Independent => "INDEPENDENT",
        BlendSync::Cyclic => "CYCLIC_MUTABLE",
    };
    let module = if plane { PLANE_TYPES } else { LINE_TYPES };
    let set = [local, ".set_sync_mode(", module, "::SyncMode::", mode, ");"];
    w.line(&set.concat());
}

/// The lines that make a list of the tracks of the branches of each layer, each
/// bone with all its descendants, read from the skeleton the clips move. A bone
/// that is not there is told, and then no tree is made.
pub(super) fn branches(w: &mut Writer, machine: &Machine, site: &str) {
    for layer in machine
        .layers
        .iter()
        .filter(|held| !held.branches.is_empty())
    {
        let list = branched(layer);
        w.line(&["let mut ", &list, ": Vec<String> = Vec::new();"].concat());
        for branch in &layer.branches {
            // No machine is admitted with a branch of another form.
            let Some((path, bone)) = branch.rsplit_once(':') else {
                continue;
            };
            branch_of(w, &list, (path, bone), site);
        }
    }
}

fn branched(layer: &AnimationLayer) -> String {
    ["branches", &layer.id.0.to_string()].concat()
}

fn branch_of(w: &mut Writer, list: &str, (path, bone): (&str, &str), site: &str) {
    w.open("{");
    let skeleton = [
        "let skeleton = player.get_node_or_null(&player.get_root_node()).and_then(|root| ",
        "root.try_get_node_as::<godot::classes::Skeleton3D>(",
        &ty::quoted(path),
        "));",
    ];
    w.line(&skeleton.concat());
    let found = [
        "let bone = skeleton.as_ref().map_or(-1, |held| held.find_bone(",
        &ty::quoted(bone),
        "));",
    ];
    w.line(&found.concat());
    w.open("match skeleton {");
    w.open("Some(skeleton) if bone >= 0 => {");
    w.open("for held in 0..skeleton.get_bone_count() {");
    w.line("let mut at = held;");
    w.open("while at >= 0 && at != bone {");
    w.line("at = skeleton.get_bone_parent(at);");
    w.close("}");
    w.open("if at == bone {");
    let track = ty::quoted(&[path, ":"].concat());
    let push = [
        list,
        ".push([",
        &track,
        ", &skeleton.get_bone_name(held).to_string()].concat());",
    ];
    w.line(&push.concat());
    w.close("}");
    w.close("}");
    w.close("}");
    w.open("_ => {");
    let lost = ["There is no bone ", bone, " of a Skeleton3D at ", path, "."];
    super::report(w, &lost.concat(), site);
    w.line("whole = false;");
    w.close("}");
    w.close("}");
    w.close("}");
}

/// The lines that put `machine`, the layers over it and its speed in a blend
/// tree, `root`.
pub(super) fn layers(w: &mut Writer, machine: &Machine, marks: &[marks::Marked<'_>], at: &At<'_>) {
    w.line(&["let mut root = ", TREE_ROOT, "::new_gd();"].concat());
    let states = ty::quoted(STATES);
    w.line(&["root.add_node(", &states, ", &machine);"].concat());
    let mut below = String::from(STATES);
    for layer in &machine.layers {
        let id = layer.id.0.to_string();
        let (local, over) = (["l", &id].concat(), ["b", &id].concat());
        let (played, blend) = (["layer", &id].concat(), ["blend", &id].concat());
        let (played, blend_name) = (ty::quoted(&played), ty::quoted(&blend));
        // A layer has no speed of its own.
        let named = |point, clip: &str| marks::played(marks, layer.id, point, clip);
        node(w, &local, (&layer.motion, false), (&named, at));
        w.line(&["root.add_node(", &played, ", &", &local, ");"].concat());
        let kind = if layer.additive { ADD } else { REPLACE };
        let filtered = !layer.tracks.is_empty() || !layer.branches.is_empty();
        let set = if layer.sync || filtered {
            "let mut "
        } else {
            "let "
        };
        w.line(&[set, &over, " = ", kind, "::new_gd();"].concat());
        if layer.sync {
            w.line(&[&over, ".set_use_sync(true);"].concat());
        }
        if filtered {
            w.line(&[&over, ".set_filter_enabled(true);"].concat());
        }
        for track in &layer.tracks {
            let track = ty::quoted(track);
            w.line(&[&over, ".set_filter_path(", &track, ", true);"].concat());
        }
        if !layer.branches.is_empty() {
            w.open(&["for track in &", &branched(layer), " {"].concat());
            w.line(&[&over, ".set_filter_path(track.as_str(), true);"].concat());
            w.close("}");
        }
        // A filtered layer is heard and keys its curves only through these.
        if filtered {
            let own = marks.iter().filter(|held| held.part == layer.id);
            for track in own.flat_map(marks::Marked::tracks) {
                w.line(&[&over, ".set_filter_path(", &track, ", true);"].concat());
            }
        }
        w.line(&["root.add_node(", &blend_name, ", &", &over, ");"].concat());
        for (input, from) in [("0", ty::quoted(&below)), ("1", played)] {
            let ends = [&blend_name, ", ", input, ", ", &from].concat();
            w.line(&["root.connect_node(", &ends, ");"].concat());
        }
        below = blend;
    }
    let mut below = ty::quoted(&below);
    if machine.speed_parameter.is_some() {
        let speed = ty::quoted(pace::SPEED);
        let node = [&speed, ", &", pace::SCALE, "::new_gd()"].concat();
        w.line(&["root.add_node(", &node, ");"].concat());
        w.line(&["root.connect_node(", &speed, ", 0, ", &below, ");"].concat());
        below = speed;
    }
    w.line(&["root.connect_node(\"output\", 0, ", &below, ");"].concat());
}

/// The lines that give each layer of a fixed weight its weight.
pub(super) fn weights(w: &mut Writer, machine: &Machine) {
    for layer in &machine.layers {
        let LayerWeight::Fixed(weight) = layer.weight else {
            continue;
        };
        w.open("{");
        let weight = ty::float(weight.get());
        w.line(&["let weight: f64 = ", &weight, ";"].concat());
        let path = ty::quoted(&amount(layer));
        w.line(&["tree.set(", &path, ", &weight.to_variant());"].concat());
        w.close("}");
    }
}
