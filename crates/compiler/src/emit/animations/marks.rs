//! The notifies and curves of a machine, on the engine's own animations.
//!
//! Each node of the tree that plays a marked clip is given its own copy of it,
//! in a library the tree alone holds, so the author's clips are not touched.
//! The copy has value tracks on a node made for them: the engine blends them by
//! the weights it plays with, which gives each curve its value and, by a track
//! of one, each clip with notifies how much of it is seen. Where the engine
//! says the clip is, and by how much it moved, tells what was passed.
//!
//! Method tracks are not used: the engine loses the keys of a step longer than
//! the clip, and calls them for each point of a blend space.

use super::super::names::Names;
use super::super::ty;
use super::super::writer::Writer;
use super::{pace, report};
use crate::ir::{Class, Curved, Machine, Told};
use std::collections::BTreeMap;
use visual::semantic::{AnimationMotion, PartId};

/// The field that keeps the node the tracks write to.
const VALUES: &str = "animation_values";
/// The field of each clip with notifies, before its number.
const CLIP: &str = "animation_clip";
/// The library of the tree that holds the copies.
const LIBRARY: &str = "animation_values";

/// A node of the tree that plays a clip with marks.
pub(super) struct Marked<'a> {
    number: usize,
    pub(super) part: PartId,
    /// Which point of a blend space; zero for a single clip.
    point: usize,
    /// Whether an instance may be without its state.
    optional: bool,
    /// Whether it plays its clip from the end to the start.
    reversed: bool,
    /// The parameters of the tree of this node.
    path: String,
    clip: &'a str,
    /// In the order of their times.
    notifies: Vec<&'a Told>,
    curves: Vec<&'a Curved>,
}

impl Marked<'_> {
    fn probe(&self) -> String {
        ["probe", &self.number.to_string()].concat()
    }

    fn keys(&self) -> impl Iterator<Item = String> {
        let probe = (!self.notifies.is_empty()).then(|| self.probe());
        let curves = self.curves.iter();
        let curves = curves.map(|held| ["curve_", &held.name].concat());
        probe.into_iter().chain(curves)
    }

    /// The paths of its tracks, as the generated code writes them.
    pub(super) fn tracks(&self) -> impl Iterator<Item = String> {
        self.keys().map(|key| {
            let key = ty::quoted(&[":metadata/", &key].concat());
            ["&[values_at.as_str(), ", &key, "].concat()"].concat()
        })
    }
}

/// Every node of the tree of `machine` that plays a marked clip.
pub(super) fn marked(machine: &Machine) -> Vec<Marked<'_>> {
    let states = machine.states.iter().map(|held| {
        let path = pace::played_path(machine, held);
        let ways = (held.is_reversed(), held.optional);
        (held.id, path, &held.motion, ways)
    });
    let layers = machine.layers.iter().map(|held| {
        let path = ["parameters/layer", &held.id.0.to_string()].concat();
        (held.id, path, &held.motion, (false, false))
    });
    let mut found = Vec::new();
    for (part, path, played, (reversed, optional)) in states.chain(layers) {
        for (point, clip) in played.clips().enumerate() {
            let of = |id: PartId, held: &str| id == part && held == clip;
            let mut notifies: Vec<&Told> = machine
                .notifies
                .iter()
                .filter(|held| of(held.part, &held.clip))
                .collect();
            notifies.sort_by(|held, next| held.time.total_cmp(&next.time));
            let curves: Vec<&Curved> = machine
                .curves
                .iter()
                .filter(|held| of(held.part, &held.clip))
                .collect();
            if notifies.is_empty() && curves.is_empty() {
                continue;
            }
            // The engine names the points of a blend space by their order.
            let path = match played {
                // An alias plays no clip, so it is never here.
                AnimationMotion::Clip(_) | AnimationMotion::Alias(_) => path.clone(),
                AnimationMotion::Space(_) => [&path, "/", &point.to_string()].concat(),
            };
            found.push(Marked {
                number: found.len(),
                part,
                point,
                optional,
                reversed,
                path,
                clip,
                notifies,
                curves,
            });
        }
    }
    found
}

/// The name the node of the point `point` of `part` plays `clip` by.
pub(super) fn played(marks: &[Marked<'_>], part: PartId, point: usize, clip: &str) -> String {
    let mut marks = marks.iter();
    let found = marks.find(|held| held.part == part && held.point == point);
    found.map_or_else(
        || String::from(clip),
        |held| [LIBRARY, "/", &held.number.to_string()].concat(),
    )
}

/// The lines that refuse a mark that is past the end of its clip.
pub(super) fn checks(w: &mut Writer, marks: &[Marked<'_>], site: &str) {
    for held in marks {
        let notified = held.notifies.iter().map(|held| held.time);
        let keyed = held.curves.iter().flat_map(|held| held.keys.iter());
        let last = notified
            .chain(keyed.map(|(time, _)| *time))
            .reduce(f64::max);
        let Some(last) = last else {
            continue;
        };
        let guarded = guard(w, held);
        // A key at the very end is not lost to how the length is rounded.
        let past = [
            "if player.get_animation(",
            &ty::quoted(held.clip),
            ").is_some_and(|held| held.get_length() + 0.0001 < ",
            &ty::float(last),
            ") {",
        ];
        w.open(&past.concat());
        let lost = [
            "A notify or a curve key is past the end of the clip ",
            held.clip,
            ".",
        ];
        report(w, &lost.concat(), site);
        w.line("whole = false;");
        w.close("}");
        if guarded {
            w.close("}");
        }
    }
}

/// Open the test that the instance has the state of `held`, if it may not.
fn guard(w: &mut Writer, held: &Marked<'_>) -> bool {
    if held.optional {
        w.open(&["if ", &super::has(held.part), " {"].concat());
    }
    held.optional
}

/// The lines that make the node the tracks write to and the copies of the clips.
pub(super) fn copies(w: &mut Writer, marks: &[Marked<'_>], site: &str) {
    if marks.is_empty() {
        return;
    }
    // What the paths of the tracks of its clips start at.
    w.open("let Some(player_root) = player.get_node_or_null(&player.get_root_node()) else {");
    report(w, "The AnimationPlayer has no root node.", site);
    w.line("return;");
    w.close("};");
    w.line("let mut values = godot::classes::Node::new_alloc();");
    w.line("values.set_name(\"AnimationValues\");");
    w.line("this.clone().add_child(&values);");
    w.line("let values_at = player_root.get_path_to(&values).to_string();");
    for key in marks.iter().flat_map(Marked::keys) {
        let key = ty::quoted(&key);
        w.line(&["values.set_meta(", &key, ", &0.0_f64.to_variant());"].concat());
    }
    w.line("let mut copies = godot::classes::AnimationLibrary::new_gd();");
    for held in marks {
        let guarded = guard(w, held);
        copy(w, held, site);
        if guarded {
            w.close("}");
        }
    }
}

fn track(w: &mut Writer, key: &str) {
    let key = ty::quoted(&[":metadata/", key].concat());
    w.line("let track = copy.add_track(godot::classes::animation::TrackType::VALUE);");
    let path = ["&[values_at.as_str(), ", &key, "].concat()"].concat();
    w.line(&["copy.track_set_path(track, ", &path, ");"].concat());
}

fn key(w: &mut Writer, (time, value): (f64, f64)) {
    let (time, value) = (ty::float(time), ty::float(value));
    let line = [
        "copy.track_insert_key(track, ",
        &time,
        ", &(",
        &value,
        " as f64).to_variant());",
    ];
    w.line(&line.concat());
}

/// The lines that leave the set up half way: the nodes it already put under
/// the instance are freed, so none stays there without a tree.
fn give_up(w: &mut Writer, added: &[&str]) {
    for node in added {
        w.line(&[node, ".free();"].concat());
    }
    w.line("return;");
}

fn copy(w: &mut Writer, held: &Marked<'_>, site: &str) {
    let clip = ty::quoted(held.clip);
    w.open("{");
    w.open(
        &[
            "let Some(source) = player.get_animation(",
            &clip,
            ") else {",
        ]
        .concat(),
    );
    give_up(w, &["values"]);
    w.close("};");
    w.line("let mut copy = source.duplicate_resource();");
    if !held.notifies.is_empty() {
        w.open("{");
        track(w, &held.probe());
        key(w, (0.0, 1.0));
        w.close("}");
    }
    for curve in &held.curves {
        w.open("{");
        track(w, &["curve_", &curve.name].concat());
        // Outside its keys a curve holds the nearest, also across a loop.
        w.line("copy.track_set_interpolation_loop_wrap(track, false);");
        for held in &curve.keys {
            key(w, *held);
        }
        w.close("}");
    }
    let name = ty::quoted(&held.number.to_string());
    let add = [
        "if copies.add_animation(",
        &name,
        ", &copy) != godot::global::Error::OK {",
    ];
    w.open(&add.concat());
    report(w, "A marked clip could not be copied.", site);
    give_up(w, &["values"]);
    w.close("}");
    w.close("}");
}

/// The lines that give the tree the player's libraries and that of the copies.
/// The tree takes them itself: given the player, it would drop the copies when
/// the player's libraries change.
pub(super) fn libraries(w: &mut Writer, marks: &[Marked<'_>], site: &str) {
    if marks.is_empty() {
        w.line("let path = tree.get_path_to(&player);");
        w.line("tree.set_animation_player(&path);");
        return;
    }
    let own = ty::quoted(LIBRARY);
    w.line("let root_at = tree.get_path_to(&player_root);");
    w.line("tree.set_root_node(&root_at);");
    w.line("let mut taken = true;");
    w.open("for name in player.get_animation_library_list().iter_shared() {");
    w.open("if let Some(held) = player.get_animation_library(&name) {");
    w.line("taken &= tree.add_animation_library(&name, &held) == godot::global::Error::OK;");
    w.close("}");
    w.close("}");
    let add = [
        "taken &= tree.add_animation_library(",
        &own,
        ", &copies) == godot::global::Error::OK;",
    ];
    w.line(&add.concat());
    w.open("if !taken {");
    let lost = "The libraries of the AnimationPlayer could not be given to the tree.";
    report(w, lost, site);
    give_up(w, &["tree", "values"]);
    w.close("}");
}

/// The fields an instance keeps for the marks of its machine: the name of
/// each, its type and what it starts as.
pub(in crate::emit) fn fields(class: &Class) -> Vec<(String, &'static str, &'static str)> {
    let Some(machine) = &class.machine else {
        return Vec::new();
    };
    let marks = marked(machine);
    let mut found = Vec::new();
    if !marks.is_empty() {
        let held = "Option<Gd<godot::classes::Node>>";
        found.push((String::from(VALUES), held, "None"));
    }
    for held in marks.iter().filter(|held| !held.notifies.is_empty()) {
        let field = [CLIP, &held.number.to_string()].concat();
        // Its loop mode is read when the tree is made.
        let start = "crate::timelines::Clip::new(crate::timelines::Looping::Once, false)";
        found.push((field, "crate::timelines::Clip", start));
    }
    found
}

/// The lines that keep what each step needs, once the tree is made.
pub(super) fn keep(w: &mut Writer, marks: &[Marked<'_>]) {
    if marks.is_empty() {
        return;
    }
    for held in marks.iter().filter(|held| !held.notifies.is_empty()) {
        let clip = ty::quoted(held.clip);
        let guarded = guard(w, held);
        w.open(&["if let Some(held) = player.get_animation(", &clip, ") {"].concat());
        w.open("let looping = match held.get_loop_mode() {");
        let modes = "godot::classes::animation::LoopMode::";
        let looping = "crate::timelines::Looping::";
        for (mode, way) in [("LINEAR", "Around"), ("PINGPONG", "Turning")] {
            w.line(&[modes, mode, " => ", looping, way, ","].concat());
        }
        w.line(&["_ => ", looping, "Once,"].concat());
        w.close("};");
        let set = [
            "this.clone().bind_mut().",
            CLIP,
            &held.number.to_string(),
            " = crate::timelines::Clip::new(looping, ",
            if held.reversed { "true" } else { "false" },
            ");",
        ];
        w.line(&set.concat());
        w.close("}");
        if guarded {
            w.close("}");
        }
    }
    w.line(&["this.clone().bind_mut().", VALUES, " = Some(values);"].concat());
}

/// The lines of a step that write the curves and tell the notifies passed.
pub(super) fn feed(w: &mut Writer, names: &Names<'_>, class: &Class, machine: &Machine) {
    let marks = marked(machine);
    if marks.is_empty() {
        return;
    }
    let site = machine.site.number().to_string();
    let number = |of: &str, name: &str| {
        let name = ty::quoted(name);
        let read = [of, "(&support::name(", &name, "))"].concat();
        ["support::animated(&", &read, ", ", &site, ")"].concat()
    };
    w.line(&["let kept = this.bind().", VALUES, ".clone();"].concat());
    w.open("if let Some(kept) = kept {");
    let curves = machine.curves.iter();
    let curves: BTreeMap<&str, _> = curves.map(|held| (&*held.name, held.member)).collect();
    // Before the notifies, so that what hears one reads this step's values.
    for (name, member) in curves {
        let meta = ["curve_", name].concat();
        w.line(&["let value = ", &number("kept.get_meta", &meta), ";"].concat());
        let field = names.member(class.id, member);
        w.line(&["this.clone().bind_mut().", &field, " = value;"].concat());
    }
    for held in marks.iter().filter(|held| !held.notifies.is_empty()) {
        told(w, (names, held), &number, &site);
    }
    w.close("}");
}

fn told(
    w: &mut Writer,
    (names, held): (&Names<'_>, &Marked<'_>),
    number: &dyn Fn(&str, &str) -> String,
    site: &str,
) {
    // A tree without the state of an optional clip says nothing of it.
    if held.optional {
        let at = ty::quoted(&[held.path.as_str(), "/current_position"].concat());
        let there = ["if !tree.get(&support::name(", &at, ")).is_nil() {"];
        w.open(&there.concat());
    } else {
        w.open("{");
    }
    let weight = number("kept.get_meta", &held.probe());
    w.line(&["let weight = ", &weight, ";"].concat());
    w.open("let at = [");
    for of in ["/current_position", "/current_delta", "/current_length"] {
        let read = number("tree.get", &[held.path.as_str(), of].concat());
        w.line(&[&read, ","].concat());
    }
    w.close("];");
    let step = [
        "let passed = this.clone().bind_mut().",
        CLIP,
        &held.number.to_string(),
        ".step(weight, at);",
    ];
    w.line(&step.concat());
    let marks = held.notifies.iter().map(|held| {
        let name = ty::quoted(&names.signal(held.signal));
        ["(", &ty::float(held.time), ", ", &name, ")"].concat()
    });
    let marks: Vec<String> = marks.collect();
    w.open("if let Some(passed) = passed {");
    let each = ["for name in passed.over(&[", &marks.join(", "), "]) {"];
    w.open(&each.concat());
    w.line("let mut object = this.clone();");
    // One that nobody hears is not emitted at all; blocked signals are told of either way.
    w.line("let heard = object.has_connections(&support::name(name));");
    w.line("let refused = if heard {");
    w.line("object.emit_signal(&support::name(name), &[]) != godot::global::Error::OK");
    w.line("} else { object.is_blocking_signals() };");
    w.open("if refused {");
    report(w, "A notify could not be emitted.", site);
    w.close("}");
    // What heard it may have freed the instance.
    w.line("if !this.is_instance_valid() { return; }");
    w.close("}");
    w.close("}");
    w.close("}");
}
