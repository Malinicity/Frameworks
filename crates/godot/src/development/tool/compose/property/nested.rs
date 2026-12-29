//! The properties of a resource the scene holds itself, named after the property that holds
//! it, as in `shape:radius`. A resource of a file, or of a scene this one instances or
//! inherits, is changed where it is written and not here.

use super::super::refuse_property;
use super::super::{Scene, Stop};
use super::kinds::declared;
use super::source::{Source, written_by};
use godot::classes::{Node, Object, Resource};
use godot::prelude::*;

/// What a `:` in a property name parts.
pub(super) const WITHIN: char = ':';

/// The resource `value` holds, when the scene at `scene` holds it itself: one it was just
/// given has no path, one it saved is named after its file.
pub(super) fn own(scene: &Scene, value: &Variant) -> Option<Gd<Resource>> {
    let held = value.try_to::<Option<Gd<Resource>>>().ok().flatten()?;
    let path = held.get_path().to_string();
    let ours = path
        .strip_prefix(&scene.path)
        .is_some_and(|rest| rest.starts_with("::"));
    (path.is_empty() || ours).then_some(held)
}

/// Whether the property of `node` comes from elsewhere untouched, resource and all.
pub(super) fn untouched(
    scene: &Scene,
    node: &Gd<Node>,
    at: &str,
    name: &str,
) -> Result<bool, Stop> {
    let source = Source::of(scene, node, at)?;
    let elsewhere = !source.from.is_empty();
    source.free();
    if !elsewhere {
        return Ok(false);
    }
    let written = written_by(&scene.root)?;
    Ok(!written.get(at).is_some_and(|names| names.contains(name)))
}

/// The resource that holds the last part of `path` and that part, walking from `node`.
pub(super) fn holder(
    scene: &Scene,
    node: &Gd<Node>,
    at: &str,
    path: &str,
) -> Result<(Gd<Object>, String), Stop> {
    let mut parts = path.split(WITHIN);
    let leaf = parts.next_back().map_or("", |held| held);
    let mut object = node.clone().upcast::<Object>();
    for (depth, part) in parts.enumerate() {
        if !declared(&object).iter().any(|(held, _)| held == part) {
            return Err(refuse_property("no_property", at, path));
        }
        let held = own(scene, &object.get(part));
        let held = held.ok_or_else(|| refuse_property("not_own", at, part))?;
        if depth == 0 && untouched(scene, node, at, part)? {
            return Err(refuse_property("not_own", at, part));
        }
        object = held.upcast();
    }
    Ok((object, leaf.to_owned()))
}
