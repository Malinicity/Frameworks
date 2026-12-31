//! A resource an edit gives: a file of the project, one of the disk whose content the scene then
//! holds, or one the scene holds itself, named by where it holds it, `node:property`, the
//! property as one to set, and then the position of an item when it holds a list.

use super::super::act::find;
use super::super::{Scene, Stop, refuse, refuse_property};
use super::kinds::declared;
use super::nested::{self, WITHIN, own};
use super::outside;
use godot::classes::{Resource, ResourceLoader};
use godot::prelude::*;
use std::path::Path;

pub(super) fn resource(scene: &Scene, said: &str) -> Result<Gd<Resource>, Stop> {
    // A whole path of the disk starts with what no node's name can.
    if !said.contains("://") && Path::new(said).is_absolute() {
        return outside::resource(scene, said);
    }
    // A file says its scheme, and a node's name cannot hold what parts a place.
    let place = (!said.contains("://")).then(|| said.split_once(WITHIN));
    if let Some((at, path)) = place.flatten() {
        return held(scene, at, path);
    }
    let loaded = ResourceLoader::singleton().load(said);
    loaded.ok_or_else(|| refuse("not_a_resource", "path", said))
}

/// The resource of this scene that the node at `at` holds at `path`.
fn held(scene: &Scene, at: &str, path: &str) -> Result<Gd<Resource>, Stop> {
    let node = find(scene, at)?;
    let (mut property, mut position) = (path, None);
    if let Some((list, last)) = path.rsplit_once(WITHIN)
        && let Ok(last) = last.parse::<i64>()
    {
        (property, position) = (list, Some(last));
    }
    let (holder, name) = nested::holder(scene, &node, at, property)?;
    if !declared(&holder).iter().any(|(held, _)| *held == name) {
        return Err(refuse_property("no_property", at, path));
    }
    let mut value = holder.get(name.as_str());
    if let Some(position) = position {
        value = item(&value, position);
    }
    own(scene, &value).ok_or_else(|| refuse_property("not_own", at, path))
}

/// The item at `position` of a list; nothing when it is no list that reaches there.
fn item(list: &Variant, position: i64) -> Variant {
    let reached = list.get_type() == VariantType::ARRAY
        && list
            .call("size", &[])
            .try_to::<i64>()
            .is_ok_and(|size| (0..size).contains(&position));
    if reached {
        list.call("get", &[position.to_variant()])
    } else {
        Variant::nil()
    }
}
