//! Applying an effect of the library, with or without numbers of the caller.
//!
//! A number goes under a tag, and the effect reads it there: an amount of one
//! of its changes, or its duration. Every function here takes the same path,
//! which refuses a wrong pair before anything is applied.

use super::{names, on_entity, tag_of};
use crate::AbilitySystemComponent;
use crate::report::report;
use gas_core::effects::{ApplicationStatus, EffectSpec};
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::tags::TagId;
use gas_core::world::World;
use godot::prelude::*;

/// A number under the name of a tag; an empty name brings nothing.
type Brought<'a> = (&'a StringName, f64);

/// The pairs that bring a number, or none after saying why one cannot.
fn resolved(world: &World, brought: [Brought<'_>; 2]) -> Option<[Option<(TagId, f64)>; 2]> {
    let mut found: [Option<(TagId, f64)>; 2] = [None; 2];
    for (at, (name, value)) in brought.into_iter().enumerate() {
        if name.is_empty() {
            if value != 0.0 {
                report(&["GAS_Core: a value was given without the tag it goes under."]);
                return None;
            }
            continue;
        }
        if !value.is_finite() {
            report(&[
                "GAS_Core: the value under ",
                &name.to_string(),
                " is not a finite number.",
            ]);
            return None;
        }
        let tag = tag_of(world, name)?;
        if found.iter().flatten().any(|held| held.0 == tag) {
            report(&[
                "GAS_Core: the tag ",
                &name.to_string(),
                " is given two values.",
            ]);
            return None;
        }
        *found.get_mut(at)? = Some((tag, value));
    }
    Some(found)
}

impl AbilitySystemComponent {
    fn apply_from(
        &self,
        world: &mut World,
        library: &Library,
        (from, to): (EntityId, EntityId),
        (name, level): (&StringName, f64),
        brought: [Brought<'_>; 2],
    ) -> bool {
        let Some(definition) = names::effect(library, name) else {
            report(&["GAS_Core: no effect is named ", &name.to_string()]);
            return false;
        };
        let Some(values) = resolved(world, brought) else {
            return false;
        };
        let fresh = world.make_spec(Some(from), &definition, level);
        // Without a value there is no list to make room for, and the spare is left alone.
        let carries = values.iter().any(Option::is_some);
        // A call made while this one announces itself finds no spare and uses its own.
        let kept = if carries { self.spare.take() } else { None };
        let mut spec = match kept {
            Some(mut kept) => {
                kept.clone_from(&fresh);
                kept
            }
            None => fresh,
        };
        for (tag, value) in values.into_iter().flatten() {
            spec.set_by_caller(tag, value);
        }
        let status = world.apply_spec_to_target(from, &mut spec, to).status;
        if carries {
            keep(&self.spare, world, spec);
        }
        status == ApplicationStatus::Success
    }
}

/// Keeps `spec` for its list, after giving back what the world lent it.
fn keep(spare: &std::cell::Cell<Option<EffectSpec>>, world: &World, mut spec: EffectSpec) {
    let blank = world.make_spec(spec.source, &spec.definition, spec.level);
    spec.clone_from(&blank);
    spare.set(Some(spec));
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Applies an effect of the library to this entity, as its own source.
    #[func]
    pub fn apply_effect(&self, name: StringName, level: f64) -> bool {
        let none = StringName::default();
        on_entity(self, |world, library, entity| {
            let brought = [(&none, 0.0), (&none, 0.0)];
            self.apply_from(world, library, (entity, entity), (&name, level), brought)
        })
    }

    /// As `apply_effect`, with up to two numbers, each under the tag named
    /// before it, such as the duration an effect takes from its caller. A pair
    /// with an empty tag brings nothing. A tag nobody declared, one given
    /// twice, a value without a tag or one that is not finite applies nothing.
    #[func]
    pub fn apply_effect_with(
        &self,
        name: StringName,
        level: f64,
        #[opt(default = "")] tag: StringName,
        #[opt(default = 0.0)] value: f64,
        #[opt(default = "")] second_tag: StringName,
        #[opt(default = 0.0)] second_value: f64,
    ) -> bool {
        on_entity(self, |world, library, entity| {
            let brought = [(&tag, value), (&second_tag, second_value)];
            self.apply_from(world, library, (entity, entity), (&name, level), brought)
        })
    }

    /// Applies an effect of the library to another entity, with this one as its source.
    #[func]
    pub fn apply_effect_to(
        &self,
        target: Gd<AbilitySystemComponent>,
        name: StringName,
        level: f64,
    ) -> bool {
        let none = StringName::default();
        let Some(to) = self.entity_of(&target) else {
            return false;
        };
        on_entity(self, |world, library, entity| {
            let brought = [(&none, 0.0), (&none, 0.0)];
            self.apply_from(world, library, (entity, to), (&name, level), brought)
        })
    }

    /// As `apply_effect_to`, with the numbers of `apply_effect_with`.
    #[func]
    #[expect(
        clippy::too_many_arguments,
        reason = "two fixed pairs: a graph wires each pin, and nothing is allocated for them"
    )]
    pub fn apply_effect_to_with(
        &self,
        target: Gd<AbilitySystemComponent>,
        name: StringName,
        level: f64,
        #[opt(default = "")] tag: StringName,
        #[opt(default = 0.0)] value: f64,
        #[opt(default = "")] second_tag: StringName,
        #[opt(default = 0.0)] second_value: f64,
    ) -> bool {
        let Some(to) = self.entity_of(&target) else {
            return false;
        };
        on_entity(self, |world, library, entity| {
            let brought = [(&tag, value), (&second_tag, second_value)];
            self.apply_from(world, library, (entity, to), (&name, level), brought)
        })
    }
}
