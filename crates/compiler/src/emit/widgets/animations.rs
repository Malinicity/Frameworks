//! The animations of a tree: one `AnimationPlayer` for each timeline that keys
//! its controls, so that several can play at once. The engine plays them.
//! A number has a Bezier track, which takes the curves of the timeline as they
//! are.

use super::{Writer, single, ty};
use crate::ir::Animation;
use visual::semantic::{Clock, Curve, Lanes, Track};

/// How long before a key the value of a constant one before it is still held.
const HELD: f64 = 0.001;

/// Make the player of `held` under the control `root`.
pub(super) fn write(w: &mut Writer, root: &str, held: &Animation) {
    let name = ty::quoted(&held.name);
    let timeline = &held.held;
    w.open("{");
    w.line("let mut clip = godot::classes::Animation::new_gd();");
    let length = ty::float(timeline.length.get());
    w.line(&["clip.set_length(", &length, ");"].concat());
    if timeline.repeats {
        w.line("clip.set_loop_mode(godot::classes::animation::LoopMode::LINEAR);");
    }
    for ((path, property), track) in held.keyed.iter().zip(&timeline.tracks) {
        if track.keys.is_empty() {
            continue;
        }
        let parts: &[&str] = match property.as_str() {
            "modulate" => &["r", "g", "b", "a"],
            "visible" => {
                shown(w, &[path, ":", property].concat(), track);
                continue;
            }
            _ => &["x", "y"],
        };
        for (lane, part) in parts.iter().enumerate() {
            let path = [path, ":", property, ":", part].concat();
            number(w, &path, (track, lane));
        }
    }
    w.line("let mut library = godot::classes::AnimationLibrary::new_gd();");
    w.line(&["library.add_animation(", &name, ", &clip);"].concat());
    w.line("let mut player = godot::classes::AnimationPlayer::new_alloc();");
    w.line(&["player.set_name(", &name, ");"].concat());
    w.line("player.add_animation_library(\"\", &library);");
    if timeline.clock == Clock::Physics {
        w.line(
            "player.set_callback_mode_process(godot::classes::animation_mixer::AnimationCallbackModeProcess::PHYSICS);",
        );
    }
    if timeline.starts {
        w.line(&["player.set_autoplay(", &name, ");"].concat());
    }
    w.line(&[root, ".add_child(&player);"].concat());
    w.close("}");
}

fn added(w: &mut Writer, sort: &str, path: &str) {
    let made = "let t = clip.add_track(godot::classes::animation::TrackType::";
    w.line(&[made, sort, ");"].concat());
    w.line(&["clip.track_set_path(t, ", &ty::quoted(path), ");"].concat());
}

/// A flag changes at its keys: it is set from half up.
fn shown(w: &mut Writer, path: &str, track: &Track) {
    added(w, "VALUE", path);
    w.line("clip.value_track_set_update_mode(t, godot::classes::animation::UpdateMode::DISCRETE);");
    let flag = |lanes: &Lanes| lanes.first().is_some_and(|value| value.get() >= 0.5);
    let mut insert = |time: f64, held: bool| {
        let value = if held { "&true" } else { "&false" };
        let at = ty::float(time);
        w.line(
            &[
                "clip.track_insert_key(t, ",
                &at,
                ", ",
                value,
                ".to_variant());",
            ]
            .concat(),
        );
    };
    // Before its first key a track has the value of that key.
    let first = track.keys.first().filter(|key| key.time.get() > 0.0);
    if let Some(first) = first {
        insert(0.0, flag(&first.value));
    }
    for key in &track.keys {
        insert(key.time.get(), flag(&key.value));
    }
}

/// The handles of a key: the time and value from it of each control point.
type Handle = (f64, f64);

/// One part of the value of a track, with the curve the timeline has between
/// each two keys.
fn number(w: &mut Writer, path: &str, (track, lane): (&Track, usize)) {
    added(w, "BEZIER", path);
    let of = |lanes: &Lanes| lanes.get(lane).map_or(0.0, |value| value.get());
    let mut arrives: Handle = (0.0, 0.0);
    let mut keys = track.keys.iter().peekable();
    while let Some(key) = keys.next() {
        let (time, value) = (key.time.get(), of(&key.value));
        let (mut leaves, mut next, mut stays) = ((0.0, 0.0), (0.0, 0.0), None);
        if let Some(to) = keys.peek() {
            // A third of the span keeps the time of the curve even.
            let third = (to.time.get() - time) / 3.0;
            let straight = (of(&to.value) - value) / 3.0;
            match key.curve {
                Curve::Constant => {
                    stays = Some(to.time.get() - HELD).filter(|at| *at > time);
                }
                Curve::Linear => {
                    (leaves, next) = ((third, straight), (-third, -straight));
                }
                Curve::Cubic { leave, .. } => {
                    let arrive = match to.curve {
                        Curve::Cubic { arrive, .. } => of(&arrive) * third,
                        _ => straight,
                    };
                    (leaves, next) = ((third, of(&leave) * third), (-third, -arrive));
                }
            }
        }
        point(w, (time, value), (arrives, leaves));
        if let Some(at) = stays {
            point(w, (at, value), ((0.0, 0.0), (0.0, 0.0)));
        }
        arrives = next;
    }
}

fn point(w: &mut Writer, (time, value): (f64, f64), (arrives, leaves): (Handle, Handle)) {
    let handle = |(time, value): Handle| {
        ["Vector2::new(", &single(time), ", ", &single(value), ")"].concat()
    };
    let key = [&ty::float(time), ", ", &single(value)].concat();
    let line = [
        "clip.bezier_track_insert_key_ex(t, ",
        &key,
        ").in_handle(",
        &handle(arrives),
        ").out_handle(",
        &handle(leaves),
        ").done();",
    ];
    w.line(&line.concat());
}
