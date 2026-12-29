//! What the installed library and world answer for a name the game asks by. A name is read
//! into text when it is first asked and never again: a gauge that asks every frame copies
//! none. The answers are kept by the host beside the library they come from, and go with it.

use crate::host::{library, with_names};
use gas_core::effects::EffectDefinition;
use gas_core::identity::AttributeId;
use gas_core::library::Library;
use gas_core::tags::TagId;
use gas_core::world::{AbilityDefinition, ActivationError, World};
use godot::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct Names {
    tags: HashMap<StringName, TagId>,
    attributes: HashMap<StringName, AttributeId>,
    effects: HashMap<StringName, Rc<EffectDefinition>>,
    abilities: HashMap<StringName, Rc<AbilityDefinition>>,
    /// The other way round: what a tag is called, as a name and as a text.
    shown: HashMap<TagId, (StringName, GString)>,
    /// What an attribute is called, made when it is first said.
    called: HashMap<AttributeId, StringName>,
    /// The tag a UI reads for a refused activation, made when it is first said.
    failures: Vec<(ActivationError, StringName)>,
}

/// What the engine calls `tag`, made when it is first told and never again. Empty for a tag
/// the world has no name for.
pub(crate) fn tag_name(world: &World, tag: TagId) -> (StringName, GString) {
    if let Some(found) = with_names(|names| names.shown.get(&tag).cloned()) {
        return found;
    }
    let Some(text) = world.table().name(tag) else {
        return Default::default();
    };
    let made = (StringName::from(text), GString::from(text));
    with_names(|names| names.shown.insert(tag, made.clone()));
    made
}

/// What the engine calls an attribute, made when it is first told and never again. Empty for
/// one the library has no name for.
pub(crate) fn attribute_name(attribute: AttributeId) -> StringName {
    if let Some(found) = with_names(|names| names.called.get(&attribute).cloned()) {
        return found;
    }
    let library = library();
    let text = library.as_deref().and_then(|library| {
        let mut named = library.catalog().attributes();
        named.find_map(|(name, held)| (held == attribute).then_some(name))
    });
    let Some(text) = text else {
        return StringName::default();
    };
    let made = StringName::from(&**text);
    with_names(|names| names.called.insert(attribute, made.clone()));
    made
}

/// The failure tag kept for `error`, or else what `find` says, which is then kept.
pub(crate) fn failure_name(
    error: ActivationError,
    find: impl FnOnce() -> StringName,
) -> StringName {
    let held = |names: &mut Names| {
        let found = names.failures.iter().find(|held| held.0 == error);
        found.map(|held| held.1.clone())
    };
    if let Some(found) = with_names(held) {
        return found;
    }
    let made = find();
    with_names(|names| names.failures.push((error, made.clone())));
    made
}

/// The answer kept for `name`, or else what `find` says of its text, which is then kept.
/// A name nobody declared is kept nowhere: asking for it again reads it again.
fn known<T: Clone>(
    held: fn(&mut Names) -> &mut HashMap<StringName, T>,
    name: &StringName,
    find: impl FnOnce(&str) -> Option<T>,
) -> Option<T> {
    if let Some(found) = with_names(|names| held(names).get(name).cloned()) {
        return Some(found);
    }
    let found = find(&name.to_string())?;
    with_names(|names| held(names).insert(name.clone(), found.clone()));
    Some(found)
}

pub(super) fn tag(world: &World, name: &StringName) -> Option<TagId> {
    known(
        |names| &mut names.tags,
        name,
        |text| world.table().find(text),
    )
}

pub(super) fn attribute(library: &Library, name: &StringName) -> Option<AttributeId> {
    known(
        |names| &mut names.attributes,
        name,
        |text| library.attribute_id(text),
    )
}

pub(super) fn effect(library: &Library, name: &StringName) -> Option<Rc<EffectDefinition>> {
    known(
        |names| &mut names.effects,
        name,
        |text| library.find_effect(text).cloned(),
    )
}

pub(super) fn ability(library: &Library, name: &StringName) -> Option<Rc<AbilityDefinition>> {
    known(
        |names| &mut names.abilities,
        name,
        |text| library.find_ability(text).cloned(),
    )
}
