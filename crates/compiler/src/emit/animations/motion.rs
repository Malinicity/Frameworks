//! The engine's node of what a state or a layer plays, and the layers over the
//! states: a `Blend2` or an `Add2` each, filtered to its tracks.

use super::super::ty;
use super::super::writer::Writer;
use super::{CLIP, marks};
use crate::ir::Machine;
use visual::semantic::{AnimationLayer, AnimationMotion, BlendAxes, BlendPoint, LayerWeight};

const TREE_ROOT: &str = "godot::classes::AnimationNodeBlendTree";
const LINE: &str = "godot::classes::AnimationNodeBlendSpace1D";
const PLANE: &str = "godot::classes::AnimationNodeBlendSpace2D";
const REPLACE: &str = "godot::classes::AnimationNodeBlend2";
const ADD: &str = "godot::classes::AnimationNodeAdd2";

/// The name of the state machine in the blend tree of a machine with layers.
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
fn clip(w: &mut Writer, local: &str, clip: &str) {
    w.line(&["let mut ", local, " = ", CLIP, "::new_gd();"].concat());
    w.line(&[local, ".set_animation(", &ty::quoted(clip), ");"].concat());
}

fn place(point: &BlendPoint, plane: bool) -> String {
    let single = |held: f64| [&ty::float(held), " as f32"].concat();
    let x = single(point.x.get());
    if !plane {
        return x;
    }
    let y = single(point.y.get());
    ["godot::builtin::Vector2::new(", &x, ", ", &y, ")"].concat()
}

/// The lines that make `local` the node of `motion`, each clip of it by the
/// name that `named` gives for its place among them.
pub(super) fn node(
    w: &mut Writer,
    local: &str,
    motion: &AnimationMotion,
    named: &dyn Fn(usize, &str) -> String,
) {
    let space = match motion {
        AnimationMotion::Clip(held) => return clip(w, local, &named(0, held)),
        AnimationMotion::Space(space) => space,
        // An alias is no node of the engine: it is told by who leaves from it.
        AnimationMotion::Alias(_) => return,
    };
    let plane = matches!(space.axes, BlendAxes::Two(_));
    let kind = if plane { PLANE } else { LINE };
    w.line(&["let mut ", local, " = ", kind, "::new_gd();"].concat());
    for (index, point) in space.points.iter().enumerate() {
        w.open("{");
        clip(w, "point", &named(index, &point.clip));
        let at = place(point, plane);
        w.line(&[local, ".add_blend_point(&point, ", &at, ");"].concat());
        w.close("}");
    }
}

/// The lines that put the layers over `machine` in a blend tree, `root`.
pub(super) fn layers(w: &mut Writer, machine: &Machine, marks: &[marks::Marked<'_>]) {
    w.line(&["let mut root = ", TREE_ROOT, "::new_gd();"].concat());
    let states = ty::quoted(STATES);
    w.line(&["root.add_node(", &states, ", &machine);"].concat());
    let mut below = String::from(STATES);
    for layer in &machine.layers {
        let id = layer.id.0.to_string();
        let (local, over) = (["l", &id].concat(), ["b", &id].concat());
        let (played, blend) = (["layer", &id].concat(), ["blend", &id].concat());
        let (played, blend_name) = (ty::quoted(&played), ty::quoted(&blend));
        node(w, &local, &layer.motion, &|point, clip| {
            marks::played(marks, layer.id, point, clip)
        });
        w.line(&["root.add_node(", &played, ", &", &local, ");"].concat());
        let kind = if layer.additive { ADD } else { REPLACE };
        w.line(&["let mut ", &over, " = ", kind, "::new_gd();"].concat());
        if !layer.tracks.is_empty() {
            w.line(&[&over, ".set_filter_enabled(true);"].concat());
        }
        for track in &layer.tracks {
            let track = ty::quoted(track);
            w.line(&[&over, ".set_filter_path(", &track, ", true);"].concat());
        }
        // A filtered layer is heard and keys its curves only through these.
        if !layer.tracks.is_empty() {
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
    let below = ty::quoted(&below);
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
