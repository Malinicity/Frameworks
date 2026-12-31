//! Keeping inside the scene a copy of the resource a property holds, as the Inspector's Make
//! Unique. What that resource holds inside its file is copied with it; the files it uses stay
//! references. A file the engine imports, as a picture or a sound, is carried as Make Local
//! carries it: a plain copy would only name the engine's cache.

use super::super::act::{placeable, text};
use super::super::local::{Carried, file_of, imported, mend};
use super::super::{Scene, Stop, refuse_property};
use super::{give, named, nested};
use godot::classes::Resource;
use godot::classes::resource::DeepDuplicateMode;
use godot::prelude::*;
use godot::register::info::PropertyUsageFlags;

fn items(list: &Variant) -> impl Iterator<Item = Variant> {
    let size = list.call("size", &[]).try_to::<i64>();
    let list = list.clone();
    (0..size.into_iter().sum::<i64>()).map(move |index| list.call("get", &[index.to_variant()]))
}

/// Whether something `copy` keeps in the scene still reaches a resource inside `file`, which
/// could only be named by its place there.
fn reaches_into(copy: &Gd<Resource>, file: &str) -> bool {
    let within = [file, "::"].concat();
    let mut waiting = vec![copy.to_variant()];
    let mut seen = Vec::new();
    while let Some(value) = waiting.pop() {
        match value.get_type() {
            VariantType::ARRAY => waiting.extend(items(&value)),
            VariantType::DICTIONARY => {
                waiting.extend(items(&value.call("keys", &[])));
                waiting.extend(items(&value.call("values", &[])));
            }
            VariantType::OBJECT => {
                let Ok(resource) = value.try_to::<Gd<Resource>>() else {
                    continue;
                };
                let path = resource.get_path().to_string();
                if path.starts_with(&within) {
                    return true;
                }
                // A file of its own stays a reference, whatever it holds.
                if !path.is_empty() || seen.contains(&resource) {
                    continue;
                }
                for item in resource.get_property_list().iter_shared() {
                    let usage = item.get("usage").and_then(|held| held.try_to::<i64>().ok());
                    let stored = PropertyUsageFlags::STORAGE.ord() as i64;
                    if usage.is_some_and(|usage| usage & stored != 0)
                        && let Some(name) = item.get("name")
                    {
                        waiting.push(resource.get(name.stringify().to_string().as_str()));
                    }
                }
                seen.push(resource);
            }
            _ => {}
        }
    }
    false
}

/// The copy of `held` this call makes: one for every property that holds it.
fn copy_of(scene: &mut Scene, held: &Gd<Resource>) -> Result<Gd<Resource>, Stop> {
    let known = scene
        .copies
        .iter()
        .find(|(from, copy)| from == held || copy == held);
    if let Some((_, copy)) = known {
        return Ok(copy.clone());
    }
    let file = file_of(held);
    let failed = |why: &str| Stop::Failed(["tool: ", &file, why].concat());
    let copy = if imported(&file) {
        Carried::keeping_files(&scene.path).taken(held)?
    } else {
        let copy = held
            .duplicate_resource_ex()
            .deep(DeepDuplicateMode::INTERNAL)
            .done_or_null()
            .ok_or_else(|| failed(" cannot be copied"))?;
        mend(&held.to_variant(), &copy.to_variant(), &mut Vec::new());
        copy
    };
    if !file.is_empty() && reaches_into(&copy, &file) {
        return Err(failed(" holds something that cannot be copied out of it"));
    }
    scene.copies.push((held.clone(), copy.clone()));
    Ok(copy)
}

/// The list `held` with a copy of each resource it holds in its place; none when it holds no
/// resource.
fn copies_of(scene: &mut Scene, held: &Variant) -> Result<Option<Variant>, Stop> {
    let list = held.call("duplicate", &[]);
    let mut found = false;
    for (index, item) in (0_i64..).zip(items(held)) {
        let Ok(Some(resource)) = item.try_to::<Option<Gd<Resource>>>() else {
            continue;
        };
        let copy = copy_of(scene, &resource)?;
        list.call("set", &[index.to_variant(), copy.to_variant()]);
        found = true;
    }
    Ok(found.then_some(list))
}

/// `["make_unique", node, property]`.
pub(in super::super) fn make(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, path) = (text(edit, 1)?, text(edit, 2)?);
    let node = placeable(scene, &at)?;
    let (holder, name) = nested::holder(scene, &node, &at, &path)?;
    named(&holder, &at, &name, &path)?;
    let held = holder.get(name.as_str());
    let none = || refuse_property("no_resource", &at, &path);
    let copy = if held.get_type() == VariantType::ARRAY {
        copies_of(scene, &held)?.ok_or_else(none)?
    } else {
        let one = held.try_to::<Option<Gd<Resource>>>().ok().flatten();
        copy_of(scene, &one.ok_or_else(none)?)?.to_variant()
    };
    if copy == held {
        return Ok(());
    }
    scene
        .reset
        .retain(|(held, property)| *held != node || *property != path);
    let done = give(scene, &holder, (&at, &name, &path), &copy);
    done.then_some(())
        .ok_or_else(|| refuse_property("bad_value", &at, &path))
}
