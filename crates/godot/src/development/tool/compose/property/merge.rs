//! Putting tracks into a clip that keeps its others: a track takes the place of every one that
//! moves the same thing, or calls the same node, as the Animation panel has one of each.

use super::super::Stop;
use godot::classes::animation::TrackType;
use godot::classes::{Animation, Node};
use godot::prelude::*;

fn of_bone(held: &str, what: &str) -> String {
    if held.is_empty() {
        what.to_owned()
    } else {
        [held, ":", what].concat()
    }
}

/// What a track acts on: the node it reaches from the root of its player, and what of it.
fn acted(base: &Gd<Node>, clip: &Gd<Animation>, track: i32) -> (String, String) {
    let path = clip.track_get_path(track).to_string();
    let node: String = path.split(':').take(1).collect();
    let held: String = path.splitn(2, ':').skip(1).collect();
    let held = held.as_str();
    let node = base.get_node_or_null(&NodePath::from(&node)).map_or_else(
        || node.clone(),
        |found| found.instance_id().to_i64().to_string(),
    );
    // An imported clip moves a node by tracks of its transform, a keyed one by its property.
    let what = match clip.track_get_type(track) {
        TrackType::POSITION_3D => of_bone(held, "position"),
        TrackType::ROTATION_3D => of_bone(held, "rotation"),
        TrackType::SCALE_3D => of_bone(held, "scale"),
        TrackType::BLEND_SHAPE => ["blend_shapes/", held].concat(),
        TrackType::METHOD => String::from("()"),
        TrackType::AUDIO => String::from("audio"),
        TrackType::ANIMATION => String::from("animation"),
        _ if held == "quaternion" => String::from("rotation"),
        _ => held.to_owned(),
    };
    (node, what)
}

/// Move the tracks of `given` into `clip`.
pub(super) fn into(
    base: &Gd<Node>,
    clip: &mut Gd<Animation>,
    given: &Gd<Animation>,
    name: &str,
) -> Result<(), Stop> {
    let taken: Vec<_> = (0..given.get_track_count())
        .map(|track| acted(base, given, track))
        .collect();
    for track in (0..clip.get_track_count()).rev() {
        if !taken.contains(&acted(base, clip, track)) {
            continue;
        }
        if clip.track_is_compressed(track) {
            let why = [
                "tool: a compressed track of ",
                name,
                " cannot be replaced; import its file without compression",
            ];
            return Err(Stop::Failed(why.concat()));
        }
        clip.remove_track(track);
    }
    let mut given = given.clone();
    for track in 0..given.get_track_count() {
        given.copy_track(track, &*clip);
    }
    Ok(())
}
