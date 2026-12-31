//! What names a clip of a player, which a rename moves with it: the player's next animations,
//! the AnimationTree nodes that read the player and the tracks that play it. Its autoplay and
//! blend times move with the engine's own rename. A resource or library of this scene is
//! copied before it is changed, and one that is a file of the project refuses the rename.

use super::clips::carried;
use super::local::{Carried, file_of_own, under};
use super::{Refused, Scene, Stop};
use godot::classes::animation::TrackType;
use godot::classes::{
    Animation, AnimationLibrary, AnimationMixer, AnimationNode, AnimationPlayer, AnimationTree,
    Node, Resource,
};
use godot::global::Error;
use godot::prelude::*;

/// The old name of a clip and its new one.
#[derive(Clone, Copy)]
pub(super) struct Renamed<'a> {
    pub(super) from: &'a str,
    pub(super) to: &'a str,
}

impl Renamed<'_> {
    fn of<'n>(&'n self, name: &'n str) -> &'n str {
        if name == self.from { self.to } else { name }
    }
}

fn referenced(by: &str, property: &str, path: &str) -> Stop {
    Stop::Refused(Refused {
        code: "referenced",
        fields: vec![
            ("by", by.to_owned()),
            ("property", property.to_owned()),
            ("path", path.to_owned()),
        ],
    })
}

fn nodes(scene: &Scene) -> Vec<Gd<Node>> {
    let mut all = Vec::new();
    under(&scene.root, &mut all);
    all
}

/// Whether what a node holds is saved with this scene.
fn saved(scene: &Scene, node: &Gd<Node>) -> bool {
    *node == scene.root || node.get_owner().is_some_and(|held| held == scene.root)
}

fn anim_player(node: &Gd<Node>) -> Option<NodePath> {
    let held = node.clone().try_cast::<AnimationTree>().ok()?;
    let held = held.get("anim_player").try_to::<NodePath>().ok()?;
    (!held.is_empty()).then_some(held)
}

/// A blend time of an inherited player cannot be taken back: the engine's property only adds
/// them, so the base's would return with the old name each time the scene is read.
pub(super) fn base_blends(
    scene: &Scene,
    player: &Gd<Node>,
    at: &str,
    from: &str,
) -> Result<(), Stop> {
    if !scene.inherited.contains(&player.instance_id().to_i64()) {
        return Ok(());
    }
    let held = player.get("blend_times").try_to::<VarArray>().ok();
    let named = held.is_some_and(|held| held.iter_shared().any(|item| item.to_string() == from));
    if named {
        Err(referenced(at, "blend_times", from))
    } else {
        Ok(())
    }
}

/// The next animations that name the clip, taken before its player's clips change. The old
/// name is left with none, which a later clip of that name would otherwise take up.
pub(super) fn taken_next(player: &Gd<AnimationMixer>, from: &str) -> Vec<(String, String)> {
    let Ok(mut player) = player.clone().try_cast::<AnimationPlayer>() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for name in player.get_animation_list().as_slice() {
        let name = name.to_string();
        let next = player.animation_get_next(name.as_str()).to_string();
        if !next.is_empty() && (name == from || next == from) {
            found.push((name, next));
        }
    }
    if found.iter().any(|(name, _)| name == from) {
        player.animation_set_next(from, "");
    }
    found
}

pub(super) fn give_next(player: &Gd<AnimationMixer>, taken: &[(String, String)], renamed: Renamed) {
    let Ok(mut player) = player.clone().try_cast::<AnimationPlayer>() else {
        return;
    };
    for (name, next) in taken {
        player.animation_set_next(renamed.of(name), renamed.of(next));
    }
}

/// The animation nodes a node of a tree holds.
fn held(node: &Gd<Resource>) -> Vec<Gd<Resource>> {
    let names = Carried::written(&node.to_variant());
    let found = names.iter().filter_map(|name| {
        let held = node.get(name.as_str()).try_to::<Gd<AnimationNode>>();
        held.ok().map(Gd::upcast)
    });
    found.collect()
}

fn plays(node: &Gd<Resource>, clip: &str) -> bool {
    node.is_class("AnimationNodeAnimation") && node.get("animation").to_string() == clip
}

/// Whether a tree of nodes names the clip; the file that holds the one that does, if any.
fn named(node: &Gd<Resource>, clip: &str, within: Option<&str>) -> Result<bool, String> {
    let file = file_of_own(node);
    let file = file.as_deref().or(within);
    let mut found = plays(node, clip);
    if let Some(file) = file.filter(|_| found) {
        return Err(file.to_owned());
    }
    for child in held(node) {
        found |= named(&child, clip, file)?;
    }
    Ok(found)
}

fn rename_in(node: &mut Gd<Resource>, renamed: Renamed) {
    if plays(node, renamed.from) {
        node.set("animation", &StringName::from(renamed.to).to_variant());
    }
    for mut child in held(node) {
        rename_in(&mut child, renamed);
    }
}

/// Every AnimationTree that reads the player names the clip by its new name. A tree that holds
/// the player's library itself is given the renamed one.
pub(super) fn trees(
    scene: &mut Scene,
    player: &Gd<Node>,
    renamed: Renamed,
    (old, new): (&Gd<AnimationLibrary>, &Gd<AnimationLibrary>),
) -> Result<(), Stop> {
    // Trees that shared their nodes go on sharing the renamed copy.
    let mut copies: Vec<(Gd<Resource>, Gd<Resource>)> = Vec::new();
    for mut node in nodes(scene) {
        let Ok(mut tree) = node.clone().try_cast::<AnimationTree>() else {
            continue;
        };
        let reads = anim_player(&node).map_or_else(
            || node == *player,
            |path| node.get_node_or_null(&path).as_ref() == Some(player),
        );
        if !reads {
            continue;
        }
        let unnamed = StringName::default();
        if tree.has_animation_library(&unnamed)
            && tree.get_animation_library(&unnamed).as_ref() == Some(old)
        {
            tree.remove_animation_library(&unnamed);
            if tree.add_animation_library(&unnamed, new) != Error::OK {
                return Err(Stop::Failed(String::from("tool: a tree takes no clips")));
            }
        }
        let Ok(root) = node.get("tree_root").try_to::<Gd<Resource>>() else {
            continue;
        };
        let at = scene.root.get_path_to(&node).to_string();
        let found = named(&root, renamed.from, None);
        if !found.map_err(|file| referenced(&at, "tree_root", &file))? {
            continue;
        }
        if !saved(scene, &node) {
            return Err(referenced(&at, "tree_root", renamed.from));
        }
        let known = copies.iter().find(|(from, _)| *from == root);
        let copy = match known {
            Some((_, copy)) => copy.clone(),
            None => {
                let copy = root.duplicate_resource_ex().deep_internal().done_or_null();
                let why = "tool: the tree of an AnimationTree cannot be copied";
                let mut copy = copy.ok_or_else(|| Stop::Failed(String::from(why)))?;
                rename_in(&mut copy, renamed);
                copies.push((root, copy.clone()));
                copy
            }
        };
        node.set("tree_root", &copy.to_variant());
        scene.row(
            &at,
            "tree_root",
            renamed.from.to_owned(),
            renamed.to.to_owned(),
        );
    }
    Ok(())
}

/// Refuse to take a clip out of a player while something of the scene names it: its autoplay,
/// another clip's next, a blend time, a tree that reads it or a track that plays it.
pub(super) fn unused(
    scene: &Scene,
    (player, mixer): (&Gd<Node>, &Gd<AnimationMixer>),
    at: &str,
    clip: &str,
) -> Result<(), Stop> {
    if let Ok(held) = mixer.clone().try_cast::<AnimationPlayer>() {
        if held.get_autoplay() == clip {
            return Err(referenced(at, "autoplay", clip));
        }
        for name in held.get_animation_list().as_slice() {
            let name = name.to_string();
            if name != clip && held.animation_get_next(name.as_str()) == clip {
                return Err(referenced(at, &["next/", &name].concat(), clip));
            }
        }
        let blends = player.get("blend_times").try_to::<VarArray>().ok();
        if blends.is_some_and(|held| held.iter_shared().any(|item| item.to_string() == clip)) {
            return Err(referenced(at, "blend_times", clip));
        }
    }
    for node in nodes(scene) {
        let Ok(mixer) = node.clone().try_cast::<AnimationMixer>() else {
            continue;
        };
        let place = scene.root.get_path_to(&node).to_string();
        if let Some(path) = anim_player(&node) {
            let root = node.get("tree_root").try_to::<Gd<Resource>>().ok();
            let reads = node.get_node_or_null(&path).as_ref() == Some(player);
            let plays = root.filter(|_| reads).map(|root| named(&root, clip, None));
            if plays.is_some_and(|found| found != Ok(false)) {
                return Err(referenced(&place, "tree_root", clip));
            }
            continue;
        }
        let Some(base) = mixer.get_node_or_null(&mixer.get_root_node()) else {
            continue;
        };
        for library in mixer.get_animation_library_list().iter_shared() {
            let Some(library) = mixer.get_animation_library(&library) else {
                continue;
            };
            for name in library.get_animation_list().iter_shared() {
                let held = library.get_animation(&name);
                if held.is_some_and(|held| !playing(&base, &held, player, clip).is_empty()) {
                    let property = ["clip ", &name.to_string()].concat();
                    return Err(referenced(&place, &property, clip));
                }
            }
        }
    }
    Ok(())
}

/// The keys of `clip` that play the old name on the player, by track and place.
fn playing(
    base: &Gd<Node>,
    clip: &Gd<Animation>,
    player: &Gd<Node>,
    from: &str,
) -> Vec<(i32, i32)> {
    let mut found = Vec::new();
    for track in 0..clip.get_track_count() {
        if clip.track_get_type(track) != TrackType::ANIMATION
            || base.get_node_or_null(&clip.track_get_path(track)).as_ref() != Some(player)
        {
            continue;
        }
        let keys = (0..clip.track_get_key_count(track))
            .filter(|key| clip.track_get_key_value(track, *key).to_string() == from);
        found.extend(keys.map(|key| (track, key)));
    }
    found
}

/// Every animation playback track of the scene that plays the clip on the player plays it by
/// its new name, in a copy of its clip and library.
pub(super) fn tracks(scene: &mut Scene, player: &Gd<Node>, renamed: Renamed) -> Result<(), Stop> {
    for node in nodes(scene) {
        let Ok(mut mixer) = node.clone().try_cast::<AnimationMixer>() else {
            continue;
        };
        // A tree that reads a player holds that player's clips, seen on the player's turn.
        if anim_player(&node).is_some() {
            continue;
        }
        let Some(base) = mixer.get_node_or_null(&mixer.get_root_node()) else {
            continue;
        };
        let at = scene.root.get_path_to(&node).to_string();
        for library_name in mixer.get_animation_library_list().iter_shared() {
            let Some(library) = mixer.get_animation_library(&library_name) else {
                continue;
            };
            let mut made = AnimationLibrary::new_gd();
            let mut clips = Vec::new();
            let mut changed = false;
            let path = scene.path.clone();
            let mut inside = Carried::into_scene(&path);
            for name in library.get_animation_list().iter_shared() {
                let Some(mut clip) = library.get_animation(&name) else {
                    continue;
                };
                let keys = playing(&base, &clip, player, renamed.from);
                if !keys.is_empty() {
                    let property = ["clip ", &name.to_string()].concat();
                    let file = file_of_own(&library.clone().upcast())
                        .or_else(|| file_of_own(&clip.clone().upcast()));
                    if let Some(file) = file {
                        return Err(referenced(&at, &property, &file));
                    }
                    if !saved(scene, &node) {
                        return Err(referenced(&at, &property, renamed.from));
                    }
                    let copy = clip.duplicate_resource_ex().done_or_null();
                    let copy = copy.and_then(|held| held.try_cast::<Animation>().ok());
                    let why = "tool: a clip cannot be copied";
                    clip = copy.ok_or_else(|| Stop::Failed(String::from(why)))?;
                    for (track, key) in keys {
                        let value = StringName::from(renamed.to).to_variant();
                        clip.track_set_key_value(track, key, &value);
                    }
                    changed = true;
                    scene.row(
                        &at,
                        &property,
                        renamed.from.to_owned(),
                        renamed.to.to_owned(),
                    );
                }
                clips.push((name, clip));
            }
            if !changed {
                continue;
            }
            for (name, clip) in clips {
                if made.add_animation(&name, &carried(&mut inside, clip)?) != Error::OK {
                    return Err(Stop::Failed(String::from("tool: a clip was not kept")));
                }
            }
            mixer.remove_animation_library(&library_name);
            if mixer.add_animation_library(&library_name, &made) != Error::OK {
                return Err(Stop::Failed(["tool: ", &at, " takes no clips"].concat()));
            }
        }
    }
    Ok(())
}
