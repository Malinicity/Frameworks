//! Each edit, and what has to hold of the nodes it touches.

use super::super::super::OURS;
use super::super::refs;
use super::super::{instance_as, load, place};
use super::{
    Refused, Scene, Stop, bake, cells, class, clips, collision, inheritance, local, property,
    ragdoll, refuse,
};
use godot::classes::packed_scene::GenEditState;
use godot::classes::{ClassDb, Node, Node2D, Node3D, PackedScene, SceneState};
use godot::global::var_to_str;
use godot::prelude::*;
use std::collections::BTreeSet;

fn packed(path: &str) -> Option<Gd<PackedScene>> {
    load(path).ok()?.try_cast::<PackedScene>().ok()
}

/// Every class the scene and what it is made of name must be one the engine has: it makes
/// something else in the place of one it has not, and saving would keep that.
pub(super) fn admit(path: &str) -> Result<(), Stop> {
    let scene = packed(path).ok_or_else(|| refuse("not_a_scene", "scene", path))?;
    let mut waiting: Vec<Gd<SceneState>> = scene.get_state().into_iter().collect();
    let mut seen = BTreeSet::new();
    while let Some(state) = waiting.pop() {
        if !seen.insert(state.instance_id().to_i64()) {
            continue;
        }
        for index in 0..state.get_node_count() {
            let class = state.get_node_type(index);
            if !class.is_empty() && !ClassDb::singleton().class_exists(&class) {
                return Err(refuse("unknown_class", "class", &class.to_string()));
            }
            let inner = state.get_node_instance(index);
            waiting.extend(inner.and_then(|held| held.get_state()));
        }
    }
    Ok(())
}

/// The scene the one at `path` inherits.
pub(super) fn base(path: &str) -> Option<Gd<PackedScene>> {
    packed(path)
        .and_then(|scene| scene.get_state())
        .filter(|state| state.get_node_count() > 0)
        .and_then(|state| state.get_node_instance(0))
}

pub(super) fn inherited(path: &str, root: &Gd<Node>) -> Result<BTreeSet<i64>, Stop> {
    let mut found = BTreeSet::new();
    let Some(base) = base(path) else {
        return Ok(found);
    };
    let base = base
        .instantiate()
        .ok_or_else(|| ["tool: the scene ", path, " inherits cannot be made"].concat())?;
    for node in refs::tree(&base) {
        let at = place(&base, &node);
        let held = root.get_node_or_null(&NodePath::from(at.as_str()));
        found.extend(held.map(|held| held.instance_id().to_i64()));
    }
    base.free();
    Ok(found)
}

pub(super) fn text(edit: &VarArray, index: usize) -> Result<String, Stop> {
    edit.get(index)
        .map(|held| held.stringify().to_string())
        .ok_or_else(|| Stop::Failed(String::from("tool: an edit is not well formed")))
}

/// The numbers of an edit, or nothing where it leaves them as they are.
fn numbers<const N: usize>(edit: &VarArray, index: usize) -> Result<Option<[f32; N]>, Stop> {
    let held = edit.get(index).filter(|held| !held.is_nil());
    let Some(held) = held else {
        return Ok(None);
    };
    let malformed = || Stop::Failed(String::from("tool: an edit is not well formed"));
    let list = held.try_to::<VarArray>().map_err(|_| malformed())?;
    let read: Vec<f32> = list
        .iter_shared()
        .filter_map(|item| item.try_to::<f64>().ok())
        .map(|item| item as f32)
        .collect();
    <[f32; N]>::try_from(read)
        .map(Some)
        .map_err(|_| malformed())
}

pub(super) fn find(scene: &Scene, at: &str) -> Result<Gd<Node>, Stop> {
    if at == "." {
        return Ok(scene.root.clone());
    }
    let plain = at
        .split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.starts_with('%'));
    let path = NodePath::from(at);
    let held = scene.root.get_node_or_null(&path).filter(|_| plain);
    held.ok_or_else(|| refuse("missing", "node", at))
}

/// Whether the node is written in this scene, and not in one it instances.
fn written(scene: &Scene, node: &Gd<Node>, at: &str) -> Result<(), Stop> {
    let own = *node == scene.root || node.get_owner().is_some_and(|held| held == scene.root);
    if own {
        Ok(())
    } else {
        Err(refuse("instanced", "node", at))
    }
}

fn not_inherited(scene: &Scene, node: &Gd<Node>, at: &str) -> Result<(), Stop> {
    let inherited = scene.inherited.contains(&node.instance_id().to_i64());
    if inherited && *node != scene.root {
        Err(refuse("inherited", "node", at))
    } else {
        Ok(())
    }
}

/// A node that this scene may take out, call otherwise or put elsewhere.
fn movable(scene: &Scene, at: &str) -> Result<Gd<Node>, Stop> {
    let node = find(scene, at)?;
    if node == scene.root {
        return Err(Stop::Refused(Refused {
            code: "root",
            fields: Vec::new(),
        }));
    }
    written(scene, &node, at)?;
    not_inherited(scene, &node, at)?;
    Ok(node)
}

fn parent_of(node: &Gd<Node>, at: &str) -> Result<Gd<Node>, Stop> {
    node.get_parent()
        .ok_or_else(|| refuse("missing", "node", at))
}

/// A name the engine takes as it is.
fn valid_name(name: &str) -> Result<(), Stop> {
    let valid = GString::from(name).validate_node_name();
    if name.is_empty() || valid != name {
        return Err(refuse("bad_name", "name", name));
    }
    Ok(())
}

/// A name the engine takes as it is, and that no other child of `parent` has.
fn free_name(parent: &Gd<Node>, name: &str, except: Option<&Gd<Node>>) -> Result<(), Stop> {
    valid_name(name)?;
    let wanted = StringName::from(name);
    let taken = parent
        .get_children_ex()
        .include_internal(true)
        .done()
        .iter_shared()
        .any(|child| Some(&child) != except && child.get_name() == wanted);
    if taken {
        Err(refuse("name_taken", "name", name))
    } else {
        Ok(())
    }
}

fn put(scene: &mut Scene, parent: &Gd<Node>, mut node: Gd<Node>, name: &str) -> String {
    node.set_name(name);
    let mut parent = parent.clone();
    parent.add_child(&node);
    node.set_owner(&scene.root);
    place(&scene.root, &node)
}

/// The parent of a new node, once its name is free there.
fn new_child(scene: &Scene, at: &str, name: &str) -> Result<Gd<Node>, Stop> {
    let parent = find(scene, at)?;
    written(scene, &parent, at)?;
    free_name(&parent, name, None)?;
    Ok(parent)
}

fn add(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, name, class) = (text(edit, 1)?, text(edit, 2)?, text(edit, 3)?);
    let parent = new_child(scene, &at, &name)?;
    let node = create(&class)?;
    let at = put(scene, &parent, node, &name);
    scene.row(&at, "added", String::new(), class);
    Ok(())
}

/// A new node of a class this scene may be given.
pub(super) fn create(class: &str) -> Result<Gd<Node>, Stop> {
    let unknown = || refuse("unknown_class", "class", class);
    let held = StringName::from(class);
    let classes = ClassDb::singleton();
    let made = classes.class_exists(&held)
        && classes.is_parent_class(&held, "Node")
        && classes.can_instantiate(&held)
        && !OURS.contains(&class);
    if !made {
        return Err(unknown());
    }
    let node = classes.instantiate(&held).try_to::<Gd<Node>>();
    node.map_err(|_| unknown())
}

/// Add a node a tool made apart, under the name it was given.
pub(super) fn adopt(scene: &mut Scene, at: &str, node: Gd<Node>) -> Result<(), Stop> {
    let (name, class) = (node.get_name().to_string(), node.get_class().to_string());
    let parent = new_child(scene, at, &name)?;
    if OURS.contains(&class.as_str()) {
        return Err(refuse("unknown_class", "class", &class));
    }
    let at = put(scene, &parent, node, &name);
    scene.row(&at, "added", String::new(), class);
    Ok(())
}

fn instance(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, name, part) = (text(edit, 1)?, text(edit, 2)?, text(edit, 3)?);
    let parent = new_child(scene, &at, &name)?;
    if part == scene.path {
        return Err(refuse("recursive", "scene", &part));
    }
    let node = instance_as(&part, GenEditState::INSTANCE)
        .map_err(|_| refuse("not_a_scene", "scene", &part))?;
    let at = put(scene, &parent, node, &name);
    scene.row(&at, "instance", String::new(), part);
    Ok(())
}

fn remove(scene: &mut Scene, edit: &VarArray) -> Result<Gd<Node>, Stop> {
    let at = text(edit, 1)?;
    let node = movable(scene, &at)?;
    if let Some((from, to)) = refs::crossing(&scene.root, &node) {
        return Err(Stop::Refused(Refused {
            code: "connected",
            fields: vec![("node", from), ("other", to)],
        }));
    }
    let class = node.get_class().to_string();
    parent_of(&node, &at)?.remove_child(&node);
    scene.row(&at, "removed", class, String::new());
    Ok(node)
}

fn rename(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, name) = (text(edit, 1)?, text(edit, 2)?);
    let mut node = find(scene, &at)?;
    // The root is called otherwise as any node is, as the Scene dock lets it: no path of the
    // scene and no scene that instances it goes by its name. It has no siblings.
    if node == scene.root {
        valid_name(&name)?;
    } else {
        node = movable(scene, &at)?;
        free_name(&parent_of(&node, &at)?, &name, Some(&node))?;
    }
    let before = node.get_name().to_string();
    node.set_name(name.as_str());
    scene.row(&at, "name", before, name);
    Ok(())
}

fn reparent(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, to) = (text(edit, 1)?, text(edit, 2)?);
    let node = movable(scene, &at)?;
    let mut parent = find(scene, &to)?;
    if parent == node || node.is_ancestor_of(&parent) {
        return Err(refuse("cycle", "node", &at));
    }
    written(scene, &parent, &to)?;
    let mut old = parent_of(&node, &at)?;
    if old == parent {
        return Ok(());
    }
    free_name(&parent, &node.get_name().to_string(), None)?;
    // Leaving the tree takes the owner away, and a node without one is not saved.
    let owned: Vec<Gd<Node>> = refs::tree(&node)
        .into_iter()
        .filter(|held| held.get_owner().is_some_and(|owner| owner == scene.root))
        .collect();
    let before = place(&scene.root, &old);
    old.remove_child(&node);
    parent.add_child(&node);
    for mut held in owned {
        held.set_owner(&scene.root);
    }
    scene.row(&at, "parent", before, to);
    Ok(())
}

fn reorder(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, index) = (text(edit, 1)?, text(edit, 2)?);
    let node = movable(scene, &at)?;
    let mut parent = parent_of(&node, &at)?;
    let wanted = index
        .parse::<f64>()
        .ok()
        .map(|held| held as i64)
        .and_then(|held| i32::try_from(held).ok())
        .filter(|held| *held >= 0 && *held < parent.get_child_count())
        .ok_or_else(|| refuse("index", "index", index.trim_end_matches(".0")))?;
    let before = node.get_index();
    parent.move_child(&node, wanted);
    scene.row(&at, "index", before.to_string(), wanted.to_string());
    Ok(())
}

/// A node whose place and properties this scene may say. An inherited node is one, and so is
/// one inside an instance: the scene saves what differs and the rest stays where it is written.
/// Each instance on the way is marked as the engine's Editable Children, or it saves nothing
/// of what is inside.
pub(super) fn placeable(scene: &Scene, at: &str) -> Result<Gd<Node>, Stop> {
    let node = find(scene, at)?;
    let mut held = node.clone();
    while held != scene.root {
        let owner = held.get_owner();
        let owner = owner.ok_or_else(|| refuse("instanced", "node", at))?;
        if owner != scene.root {
            scene.root.clone().set_editable_instance(&owner, true);
        }
        held = owner;
    }
    Ok(node)
}

/// A node written in this scene, and not in one it instances: what is inside its resources or
/// its class is this scene's to change.
pub(super) fn authored(scene: &Scene, at: &str) -> Result<Gd<Node>, Stop> {
    let node = find(scene, at)?;
    written(scene, &node, at)?;
    Ok(node)
}

/// The instance this scene writes that holds `node`, when the node is inside one.
pub(super) fn instance_holding(scene: &Scene, node: &Gd<Node>) -> Option<Gd<Node>> {
    let outer = |held: &Gd<Node>| held.get_owner().filter(|owner| *owner != scene.root);
    if *node == scene.root {
        return None;
    }
    std::iter::successors(outer(node), outer).last()
}

/// Set one property of the place of a node, when the edit says it.
fn set(scene: &mut Scene, node: &Gd<Node>, at: &str, name: &'static str, value: Option<Variant>) {
    let Some(value) = value else {
        return;
    };
    let mut node = node.clone();
    let before = var_to_str(&node.get(name)).to_string();
    node.set(name, &value);
    let after = var_to_str(&node.get(name)).to_string();
    scene.row(at, name, before, after);
}

fn place_2d(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let at = text(edit, 1)?;
    let node = placeable(scene, &at)?;
    if node.clone().try_cast::<Node2D>().is_err() {
        return Err(refuse("wrong_kind", "node", &at));
    }
    let pair = |[x, y]: [f32; 2]| Vector2::new(x, y).to_variant();
    let one = |[held]: [f32; 1]| held.to_variant();
    let position = numbers::<2>(edit, 2)?.map(pair);
    let rotation = numbers::<1>(edit, 3)?.map(one);
    let scale = numbers::<2>(edit, 4)?.map(pair);
    let skew = numbers::<1>(edit, 5)?.map(one);
    set(scene, &node, &at, "position", position);
    set(scene, &node, &at, "rotation", rotation);
    set(scene, &node, &at, "scale", scale);
    set(scene, &node, &at, "skew", skew);
    Ok(())
}

fn place_3d(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let at = text(edit, 1)?;
    let node = placeable(scene, &at)?;
    if node.clone().try_cast::<Node3D>().is_err() {
        return Err(refuse("wrong_kind", "node", &at));
    }
    let three = |[x, y, z]: [f32; 3]| Vector3::new(x, y, z).to_variant();
    let position = numbers::<3>(edit, 2)?.map(three);
    let rotation = numbers::<3>(edit, 3)?.map(three);
    let scale = numbers::<3>(edit, 4)?.map(three);
    set(scene, &node, &at, "position", position);
    set(scene, &node, &at, "rotation", rotation);
    set(scene, &node, &at, "scale", scale);
    Ok(())
}

/// Make one edit, and give back what it took out of the scene.
pub(super) fn make(
    scene: &mut Scene,
    edit: &VarArray,
    references: &mut [refs::Reference],
) -> Result<Vec<Gd<Node>>, Stop> {
    match text(edit, 0)?.as_str() {
        "change_class" => return class::change(scene, edit, references),
        "clear_inheritance" => return inheritance::clear(scene, references),
        "add" => add(scene, edit)?,
        "instance" => instance(scene, edit)?,
        "remove" => return Ok(vec![remove(scene, edit)?]),
        "rename" => rename(scene, edit)?,
        "reparent" => reparent(scene, edit)?,
        "reorder" => reorder(scene, edit)?,
        "place_2d" => place_2d(scene, edit)?,
        "place_3d" => place_3d(scene, edit)?,
        "set" => property::set(scene, edit)?,
        "reset" => property::reset(scene, edit)?,
        "make_unique" => property::make_unique(scene, edit)?,
        "copy_property" => property::paste(scene, edit)?,
        "cells" => cells::paint(scene, edit)?,
        "bake_navigation" => bake::bake(scene, edit)?,
        "make_local" => local::make(scene, edit)?,
        "copy_animations" => clips::gather(scene, edit)?,
        "rename_animation" => clips::rename(scene, edit)?,
        "remove_animation" => clips::remove(scene, edit)?,
        "create_collision" => collision::create(scene, edit)?,
        "create_ragdoll" => ragdoll::create(scene, edit)?,
        "key_animation" => property::key(scene, edit)?,
        _ => return Err(Stop::Failed(String::from("tool: an edit is not known"))),
    }
    Ok(Vec::new())
}
