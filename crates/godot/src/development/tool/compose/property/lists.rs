//! A property that holds a list of resources, as the sounds of what a cue plays: what it
//! declares, the files an edit names for it, and the list in the type its holder keeps.

use super::super::super::super::dict::{number, text as word};
use super::super::{Scene, Stop};
use super::given;
use super::kinds::{listed, of_classes};
use godot::classes::{ClassDb, Object};
use godot::prelude::*;
use godot::register::info::PropertyHint;

/// The classes an item may be of, when `item` declares a list of resources.
pub(super) fn declared_as(item: &VarDictionary) -> Option<Vec<String>> {
    if number(item, "type") != i64::from(VariantType::ARRAY.ord()) {
        return None;
    }
    let hint = number(item, "hint");
    let stated = [PropertyHint::TYPE_STRING, PropertyHint::ARRAY_TYPE];
    if !stated.iter().any(|held| i64::from(held.ord()) == hint) {
        return None;
    }
    let said = word(item, "hint_string");
    // Items are stated as `24/17:Class,Class`; a list only typed names their class.
    let classes = match said.split_once(':') {
        Some((held, classes)) => {
            let object = VariantType::OBJECT.ord().to_string();
            let resource = PropertyHint::RESOURCE_TYPE.ord().to_string();
            (held == [object, resource].join("/")).then_some(classes)?
        }
        None => {
            let class = StringName::from(said.as_str());
            let resource = ClassDb::singleton().is_parent_class(&class, "Resource");
            resource.then_some(said.as_str())?
        }
    };
    Some(listed(classes))
}

/// What `paths` names, files or what the scene holds, when each is of a class the list takes.
pub(super) fn loaded(
    scene: &Scene,
    classes: &[String],
    paths: &Variant,
) -> Result<Option<Variant>, Stop> {
    let Ok(paths) = paths.try_to::<VarArray>() else {
        return Ok(None);
    };
    let mut items = VarArray::new();
    for path in paths.iter_shared() {
        let held = given::resource(scene, &path.stringify().to_string())?;
        if !of_classes(&held.clone().upcast::<Object>(), classes) {
            return Ok(None);
        }
        items.push(&held.to_variant());
    }
    Ok(Some(items.to_variant()))
}

/// The list `held` with `items` in the place of what it has: a class of the game takes a list
/// only of the type it declares.
pub(super) fn typed(held: &Variant, items: &Variant) -> Option<Variant> {
    if held.get_type() != VariantType::ARRAY {
        return None;
    }
    let items = items.try_to::<VarArray>().ok()?;
    let list = held.call("duplicate", &[]);
    list.call("clear", &[]);
    for item in items.iter_shared() {
        list.call("append", &[item]);
    }
    let size = list.call("size", &[]).try_to::<i64>().ok()?;
    (usize::try_from(size) == Ok(items.len())).then_some(list)
}
