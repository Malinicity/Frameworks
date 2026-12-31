//! `["key_animation", player, clip, length, loop, [track], keep]`: the clip is made, or
//! replaced, in the unnamed library of the player, and it and the library are kept in the
//! scene. A track is `[node, bone, property, [[time, value]]]`, or the calls of a node.
//! With `keep` the other tracks of the clip stay, and so do its length and loop unless given.

use super::super::act::{find, placeable, text};
use super::super::local::Carried;
use super::super::{Scene, Stop, refuse, refuse_property};
use super::kinds::{Kind, animatable, converted, kind};
use super::{calls, merge};
use godot::classes::animation::{LoopMode, TrackType, UpdateMode};
use godot::classes::{
    Animation, AnimationLibrary, AnimationMixer, Node, Object, Resource, Skeleton3D,
};
use godot::global::Error;
use godot::prelude::*;

fn malformed() -> Stop {
    Stop::Failed(String::from("tool: an edit is not well formed"))
}

pub(super) fn list(held: &VarArray, index: usize) -> Result<VarArray, Stop> {
    let item = held.get(index).ok_or_else(malformed)?;
    item.try_to::<VarArray>().map_err(|_| malformed())
}

pub(super) fn seconds(held: &VarArray, index: usize) -> Result<f64, Stop> {
    text(held, index)?.parse().map_err(|_| malformed())
}

/// One key of a track: its time and the value the property takes there.
fn keys(
    scene: &Scene,
    target: &Gd<Node>,
    (wanted, at, property): (&Kind, &str, &str),
    held: &VarArray,
    length: f64,
) -> Result<Vec<(f64, Variant)>, Stop> {
    let unfit = || refuse_property("bad_value", at, property);
    let mut found = Vec::with_capacity(held.len());
    for index in 0..held.len() {
        let key = list(held, index)?;
        let time = seconds(&key, 0)?;
        if !(0.0..=length).contains(&time) {
            return Err(unfit());
        }
        let value = converted(scene, Some(target), wanted, &list(&key, 1)?)?;
        found.push((time, value.ok_or_else(unfit)?));
    }
    Ok(found)
}

pub(super) fn added(clip: &mut Gd<Animation>, of: TrackType, path: &str) -> i32 {
    let track = clip.add_track(of);
    clip.track_set_path(track, &NodePath::from(path));
    track
}

/// Whether a value of this kind cannot be blended, so the track steps to each key.
fn stepped(wanted: &Kind) -> bool {
    matches!(
        wanted,
        Kind::Bool
            | Kind::Text(_)
            | Kind::Texts(_)
            | Kind::Path(_)
            | Kind::Paths(_)
            | Kind::Node(_)
            | Kind::Resource(_)
            | Kind::Resources(_)
    )
}

/// Add one track of the edit to `clip`, its paths told from `base`.
fn track(
    scene: &Scene,
    base: &Gd<Node>,
    clip: &mut Gd<Animation>,
    held: &VarArray,
    length: f64,
) -> Result<(), Stop> {
    let (at, bone, property) = (text(held, 0)?, text(held, 1)?, text(held, 2)?);
    let target = find(scene, &at)?;
    let path = base.get_path_to(&target).to_string();
    let written = list(held, 3)?;
    if bone.is_empty() {
        let holder = target.clone().upcast::<Object>();
        let described = animatable(&holder)
            .into_iter()
            .find(|(name, _)| *name == property);
        let described = described.ok_or_else(|| refuse_property("no_property", &at, &property))?;
        let wanted = kind(&described.1);
        let found = keys(scene, &target, (&wanted, &at, &property), &written, length)?;
        let path = [&path, ":", &property].concat();
        let index = added(clip, TrackType::VALUE, &path);
        if stepped(&wanted) {
            clip.value_track_set_update_mode(index, UpdateMode::DISCRETE);
        }
        for (time, value) in found {
            clip.track_insert_key(index, time, &value);
        }
        return Ok(());
    }
    let known = target
        .clone()
        .try_cast::<Skeleton3D>()
        .is_ok_and(|skeleton| skeleton.find_bone(bone.as_str()) >= 0);
    let of = match property.as_str() {
        "position" => TrackType::POSITION_3D,
        "rotation" => TrackType::ROTATION_3D,
        "scale" => TrackType::SCALE_3D,
        _ => return Err(refuse_property("no_property", &at, &property)),
    };
    if !known {
        return Err(refuse_property("no_property", &at, &bone));
    }
    let wanted = Kind::Numbers(VariantType::VECTOR3, 3);
    let found = keys(scene, &target, (&wanted, &at, &property), &written, length)?;
    let index = added(clip, of, &[&path, ":", &bone].concat());
    for (time, value) in found {
        let three = value.try_to::<Vector3>().map_err(|_| malformed())?;
        if of == TrackType::POSITION_3D {
            clip.position_track_insert_key(index, time, three);
        } else if of == TrackType::SCALE_3D {
            clip.scale_track_insert_key(index, time, three);
        } else {
            let turned = Quaternion::from_euler(three);
            clip.rotation_track_insert_key(index, time, turned);
        }
    }
    Ok(())
}

/// A copy of the clip `name` the player holds, for its tracks to be added to: the one held
/// may be of a file, or shared with another player.
fn copied(
    player: &Gd<AnimationMixer>,
    carried: &mut Carried,
    at: &str,
    name: &str,
) -> Result<Gd<Animation>, Stop> {
    let failed = |why: &str| Stop::Failed(["tool: ", at, why, name].concat());
    let unnamed = StringName::default();
    let own = player.has_animation_library(&unnamed);
    let own = own
        .then(|| player.get_animation_library(&unnamed))
        .flatten();
    let held = own.filter(|own| own.has_animation(name));
    let held = held.and_then(|own| own.get_animation(name));
    let held = held.ok_or_else(|| failed(" has no clip called "))?;
    let local = carried.resource(&held.upcast::<Resource>())?;
    let copy = local.duplicate_resource_ex().done_or_null();
    let copy = copy.and_then(|held| held.try_cast::<Animation>().ok());
    copy.ok_or_else(|| failed(" cannot copy its clip "))
}

pub(in super::super) fn key(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, name) = (text(edit, 1)?, text(edit, 2)?);
    let (length, looping) = (text(edit, 3)?, text(edit, 4)?);
    let others = text(edit, 6)? == "true";
    let node = placeable(scene, &at)?;
    let player = node.try_cast::<AnimationMixer>();
    let mut player = player.map_err(|_| refuse("wrong_kind", "node", &at))?;
    let base = player.get_node_or_null(&player.get_root_node());
    let base = base.ok_or_else(|| refuse_property("bad_value", &at, "root_node"))?;
    let path = scene.path.clone();
    let mut carried = Carried::into_scene(&path);
    let mut clip = if others {
        copied(&player, &mut carried, &at, &name)?
    } else {
        Animation::new_gd()
    };
    let unmeasured = || refuse_property("bad_value", &at, "length");
    let length = match length.as_str() {
        "" if others => clip.get_length(),
        "" => return Err(unmeasured()),
        _ => seconds(edit, 3)?,
    };
    if length <= 0.0 {
        return Err(unmeasured());
    }
    clip.set_length(length);
    match looping.as_str() {
        "linear" => clip.set_loop_mode(LoopMode::LINEAR),
        "pingpong" => clip.set_loop_mode(LoopMode::PINGPONG),
        "none" => clip.set_loop_mode(LoopMode::NONE),
        _ => {}
    }
    let mut given = Animation::new_gd();
    given.set_length(length);
    let tracks = list(edit, 5)?;
    for index in 0..tracks.len() {
        let held = list(&tracks, index)?;
        // The calls of a node are two items, a track of values four.
        if held.len() == 2 {
            calls::track(scene, &base, &mut given, &held, length)?;
        } else {
            track(scene, &base, &mut given, &held, length)?;
        }
    }
    merge::into(&base, &mut clip, &given, &name)?;
    keep(scene, &mut player, &mut carried, (&at, &name), &clip)
}

/// Put `clip` among the clips the player holds, every one kept in the scene.
fn keep(
    scene: &mut Scene,
    player: &mut Gd<AnimationMixer>,
    carried: &mut Carried,
    (at, name): (&str, &str),
    clip: &Gd<Animation>,
) -> Result<(), Stop> {
    let refused = || Stop::Failed(["tool: the clip ", name, " cannot be added"].concat());
    let mut library = AnimationLibrary::new_gd();
    let unnamed = StringName::default();
    let own = player.has_animation_library(&unnamed);
    let own = own
        .then(|| player.get_animation_library(&unnamed))
        .flatten();
    let mut before = Vec::new();
    for held in own.iter().flat_map(|own| {
        let names = own.get_animation_list();
        let found = names.iter_shared();
        found
            .filter_map(|name| Some((name.to_string(), own.get_animation(&name)?)))
            .collect::<Vec<_>>()
    }) {
        before.push(held.0.clone());
        if held.0 == name {
            continue;
        }
        let local = carried.resource(&held.1.upcast::<Resource>())?;
        let local = local.try_cast::<Animation>().map_err(|_| refused())?;
        if library.add_animation(held.0.as_str(), &local) != Error::OK {
            return Err(refused());
        }
    }
    if library.add_animation(name, clip) != Error::OK {
        return Err(refuse("bad_name", "name", name));
    }
    if player.has_animation_library(&unnamed) {
        player.remove_animation_library(&unnamed);
    }
    if player.add_animation_library(&unnamed, &library) != Error::OK {
        return Err(refused());
    }
    // Both sides name every clip: the one keyed alone would read as if the rest were gone.
    let after = library.get_animation_list();
    let after: Vec<String> = after.iter_shared().map(|held| held.to_string()).collect();
    scene.row(at, "animations", before.join(", "), after.join(", "));
    Ok(())
}
