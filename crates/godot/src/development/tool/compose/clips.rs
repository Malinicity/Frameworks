//! Gathering clips into one player, as the engine's Manage Animations does: every clip another
//! player holds is kept in this scene and added to the unnamed library of the player.

use super::act::{find, placeable, text};
use super::follow::{self, Renamed};
use super::local::{Carried, file_of_own};
use super::{Refused, Scene, Stop};
use godot::classes::animation::TrackType;
use godot::classes::{
    Animation, AnimationLibrary, AnimationMixer, MeshInstance3D, Node, Resource, Skeleton3D,
};
use godot::global::Error;
use godot::prelude::*;

/// The clip an imported model adds to hold its rest pose, which a player needs only once.
const REST: &str = "RESET";

fn player(node: Gd<Node>, at: &str) -> Result<Gd<AnimationMixer>, Stop> {
    let failed = |_| Stop::Failed(["tool: ", at, " is not an AnimationPlayer"].concat());
    node.try_cast::<AnimationMixer>().map_err(failed)
}

/// The clips of one library, by their names in it.
fn of(library: &Gd<AnimationLibrary>) -> Vec<(String, Gd<Animation>)> {
    let names = library.get_animation_list();
    let found = names.iter_shared().filter_map(|name| {
        let clip = library.get_animation(&name)?;
        Some((name.to_string(), clip))
    });
    found.collect()
}

/// The clip as this scene is to hold it: one of another scene or of an imported file is
/// copied into it.
pub(super) fn carried(held: &mut Carried, clip: Gd<Animation>) -> Result<Gd<Animation>, Stop> {
    let local = held
        .resource(&clip.upcast::<Resource>())?
        .try_cast::<Animation>();
    local.map_err(|_| Stop::Failed(String::from("tool: a clip was not kept")))
}

/// Whether what a track of this kind moves is under `root`: its node, and the bone, blend
/// shape or property of that node it names.
fn reaches(root: &Gd<Node>, path: &str, kind: TrackType) -> bool {
    let (node, held) = match path.split_once(':') {
        Some((node, held)) => (node, held.split(':').next()),
        None => (path, None),
    };
    let Some(node) = root.get_node_or_null(&NodePath::from(node)) else {
        return false;
    };
    let Some(held) = held else {
        return true;
    };
    match kind {
        TrackType::POSITION_3D | TrackType::ROTATION_3D | TrackType::SCALE_3D => node
            .try_cast::<Skeleton3D>()
            .is_ok_and(|skeleton| skeleton.find_bone(held) >= 0),
        TrackType::BLEND_SHAPE => node
            .try_cast::<MeshInstance3D>()
            .is_ok_and(|mut mesh| mesh.find_blend_shape_by_name(held) >= 0),
        TrackType::VALUE | TrackType::BEZIER => {
            node.get_property_list().iter_shared().any(|item| {
                item.get("name")
                    .is_some_and(|name| name.to_string() == held)
            })
        }
        _ => true,
    }
}

/// A clip moves what is under the root of its player: a track that reaches nothing there plays
/// nothing, with no word said.
fn admit(
    into: &Gd<AnimationMixer>,
    at: &str,
    name: &str,
    clip: &Gd<Animation>,
) -> Result<(), Stop> {
    let root = into.get_node_or_null(&into.get_root_node());
    for track in 0..clip.get_track_count() {
        let path = clip.track_get_path(track).to_string();
        let kind = clip.track_get_type(track);
        if !root.as_ref().is_some_and(|root| reaches(root, &path, kind)) {
            return Err(Stop::Refused(Refused {
                code: "referenced",
                fields: vec![
                    ("by", at.to_owned()),
                    ("property", ["clip ", name].concat()),
                    ("path", path),
                ],
            }));
        }
    }
    Ok(())
}

/// `["rename_animation", node, animation, name]`: a clip of the unnamed library of a player,
/// as Manage Animations renames it, with what of the scene names it.
pub(super) fn rename(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, from, to) = (text(edit, 1)?, text(edit, 2)?, text(edit, 3)?);
    let held = placeable(scene, &at)?;
    let mut into = player(held.clone(), &at)?;
    let failed = |why: &[&str]| Stop::Failed(["tool: ", &why.concat()].concat());
    if from == REST || to == REST {
        let why = ["the clip ", REST, " is the rest pose and keeps its name"];
        return Err(failed(&why));
    }
    let unnamed = StringName::default();
    let own = into.has_animation_library(&unnamed);
    let own = own.then(|| into.get_animation_library(&unnamed)).flatten();
    let missing = || failed(&[&at, " has no clip called ", &from]);
    let Some(own) = own else {
        return Err(missing());
    };
    let clips = of(&own);
    if !clips.iter().any(|(name, _)| *name == from) {
        return Err(missing());
    }
    if clips.iter().any(|(name, _)| *name == to) {
        return Err(failed(&[&at, " already has a clip called ", &to]));
    }
    // A library that is a file of the project is renamed there, not copied here.
    if file_of_own(&own.clone().upcast()).is_some() {
        return Err(failed(&[&at, " keeps its clips in a file of their own"]));
    }
    follow::base_blends(scene, &held, &at, &from)?;
    // A name the engine does not take is said before anything changes.
    let mut tried = AnimationLibrary::new_gd();
    let first = clips.first().map(|(_, clip)| clip);
    if first.is_some_and(|clip| tried.add_animation(to.as_str(), clip) != Error::OK) {
        return Err(failed(&["a clip cannot be called ", &to]));
    }
    let mut library = AnimationLibrary::new_gd();
    let path = scene.path.clone();
    let mut inside = Carried::into_scene(&path);
    for (name, clip) in clips {
        let clip = carried(&mut inside, clip)?;
        if library.add_animation(name.as_str(), &clip) != Error::OK {
            return Err(failed(&["a clip cannot be called ", &name]));
        }
    }
    let renamed = Renamed {
        from: &from,
        to: &to,
    };
    let next = follow::taken_next(&into, &from);
    into.remove_animation_library(&unnamed);
    if into.add_animation_library(&unnamed, &library) != Error::OK {
        return Err(failed(&[&at, " takes no clips"]));
    }
    // The engine's own rename moves the player's autoplay and blend times with the name.
    library.rename_animation(from.as_str(), to.as_str());
    follow::give_next(&into, &next, renamed);
    follow::trees(scene, &held, renamed, (&own, &library))?;
    follow::tracks(scene, &held, renamed)?;
    scene.row(&at, "animations", from, to);
    Ok(())
}

/// `["copy_animations", from, node]`.
pub(super) fn gather(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (source, at) = (text(edit, 1)?, text(edit, 2)?);
    let from = player(find(scene, &source)?, &source)?;
    let mut into = player(placeable(scene, &at)?, &at)?;
    let path = scene.path.clone();
    let mut carried = Carried::into_scene(&path);
    let mut library = AnimationLibrary::new_gd();
    let mut held = Vec::new();
    let unnamed = StringName::default();
    let own = into.has_animation_library(&unnamed);
    let own = own.then(|| into.get_animation_library(&unnamed)).flatten();
    let mut waiting: Vec<_> = own.iter().flat_map(of).map(|held| (false, held)).collect();
    for name in from.get_animation_library_list().iter_shared() {
        let library = from.get_animation_library(&name);
        waiting.extend(library.iter().flat_map(of).map(|held| (true, held)));
    }
    let mut added = Vec::new();
    for (given, (name, clip)) in waiting {
        if held.contains(&name) {
            if name == REST {
                continue;
            }
            let why = ["tool: ", &at, " already has a clip called ", &name].concat();
            return Err(Stop::Failed(why));
        }
        let local = self::carried(&mut carried, clip)?;
        if library.add_animation(name.as_str(), &local) != Error::OK {
            return Err(Stop::Failed(
                ["tool: the clip ", &name, " cannot be added"].concat(),
            ));
        }
        if given {
            admit(&into, &at, &name, &local)?;
            added.push(name.clone());
        }
        held.push(name);
    }
    if into.has_animation_library(&unnamed) {
        into.remove_animation_library(&unnamed);
    }
    if into.add_animation_library(&unnamed, &library) != Error::OK {
        return Err(Stop::Failed(["tool: ", &at, " takes no clips"].concat()));
    }
    scene.row(&at, "animations", String::new(), added.join(", "));
    Ok(())
}
