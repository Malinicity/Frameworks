//! How long the active effects of an entity, or a tag they grant, still have.
//! The longest one answers: -1 when it has no end, 0 when there is none. What
//! counts turns leaves no seconds.

use crate::AbilitySystemComponent;
use crate::facade::{names, on_entity, tag_of};
use crate::report::report;
use godot::prelude::*;

/// An end that never comes, as the other clocks of this node answer it.
fn answered(seconds: f64) -> f64 {
    if seconds.is_infinite() { -1.0 } else { seconds }
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Seconds left on the tag, or one below it, as the active effects grant
    /// it: -1 when one grants it for good, 0 when none does. A tag held without
    /// an effect has no time.
    #[func]
    pub fn tag_time_remaining(&self, tag: StringName) -> f64 {
        let mut left = 0.0;
        on_entity(self, |world, _, entity| {
            if let Some(id) = tag_of(world, &tag) {
                left = world.tag_family_duration_remaining(entity, id);
            }
            true
        });
        answered(left)
    }

    /// Seconds left on the active effects made from the definition: -1 when one
    /// has no end, 0 when none is active.
    #[func]
    pub fn effect_time_remaining(&self, effect: StringName) -> f64 {
        let mut left = 0.0;
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::effect(library, &effect) else {
                report(&["GAS_Core: no effect is named ", &effect.to_string()]);
                return false;
            };
            left = world.effect_duration_remaining(entity, &definition);
            true
        });
        answered(left)
    }
}
