//! What crosses the boundary that Godot has no type for.

use gas_core::identity::EntityId;
use gas_core::values::RandomSource;
use gas_core::world::Notice;
use godot::prelude::*;

/// The engine's random numbers, for a world.
#[derive(Debug, Default)]
pub struct GodotRandom;

impl RandomSource for GodotRandom {
    fn randf(&mut self) -> f32 {
        godot::global::randf() as f32
    }
}

/// What a signal speaks of beyond names and numbers. Rust reads it with
/// `bind().notice()`.
#[derive(GodotClass)]
#[class(no_init, base=RefCounted)]
pub struct GasNotice {
    entity: EntityId,
    notice: Notice,
}

impl GasNotice {
    pub(crate) fn wrap(entity: EntityId, notice: Notice) -> Gd<Self> {
        Gd::from_object(Self { entity, notice })
    }

    /// The entity the notice is about.
    pub fn entity(&self) -> EntityId {
        self.entity
    }

    pub fn notice(&self) -> &Notice {
        &self.notice
    }
}
