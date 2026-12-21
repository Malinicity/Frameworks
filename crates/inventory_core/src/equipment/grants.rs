//! What was added to an entity by one source, and so what takes it away.

use gas_core::effects::EffectDefinition;
use gas_core::identity::{AbilityHandle, EffectHandle, EntityId};
use gas_core::tags::{TagChange, TagId};
use gas_core::world::{AbilityDefinition, GrantOptions, GrantSource, RemovalPolicy, World};
use std::rc::Rc;

/// The tags, abilities and effects one source put on an entity.
#[derive(Clone, Debug, Default)]
pub struct Grants {
    abilities: Vec<AbilityHandle>,
    effects: Vec<EffectHandle>,
    tags: Vec<TagId>,
}

/// What a source brings.
pub struct Bundle<'a> {
    /// Names the source of the abilities.
    pub source: &'a Rc<str>,
    pub tags: &'a [TagId],
    pub abilities: &'a [Rc<AbilityDefinition>],
    pub effects: &'a [Rc<EffectDefinition>],
    /// Values handed to the effects as magnitudes set by the caller, by tag.
    pub by_caller: &'a [(TagId, f64)],
}

impl Grants {
    /// Takes away exactly what was added, last first.
    pub fn undo(&self, world: &mut World, owner: EntityId) {
        for handle in self.effects.iter().rev() {
            let _ = world.remove_effect(*handle, None);
        }
        for handle in self.abilities.iter().rev() {
            let _ = world.remove_ability(*handle, RemovalPolicy::CancelImmediately);
        }
        for tag in self.tags.iter().rev() {
            world.remove_tag(owner, *tag);
        }
    }

    /// Adds the whole bundle, or nothing: a refused step undoes the ones before it.
    pub fn bring(world: &mut World, owner: EntityId, bundle: &Bundle<'_>) -> Option<Self> {
        let mut done = Self::default();
        for tag in bundle.tags {
            if matches!(world.add_tag(owner, *tag), TagChange::Refused) {
                done.undo(world, owner);
                return None;
            }
            done.tags.push(*tag);
        }
        for definition in bundle.abilities {
            let options = GrantOptions {
                source: Some(GrantSource::Named(Rc::clone(bundle.source))),
                ..GrantOptions::default()
            };
            let Ok(handle) = world.grant(owner, definition, options) else {
                done.undo(world, owner);
                return None;
            };
            done.abilities.push(handle);
        }
        for definition in bundle.effects {
            let mut spec = world.make_spec(Some(owner), definition, 1.0);
            for (tag, value) in bundle.by_caller {
                spec.set_by_caller(*tag, *value);
            }
            let applied = world.apply_spec(owner, &mut spec);
            if !applied.is_ok() {
                done.undo(world, owner);
                return None;
            }
            // An instant effect leaves no handle, and nothing to take away.
            done.effects.extend(applied.handle);
        }
        Some(done)
    }
}
