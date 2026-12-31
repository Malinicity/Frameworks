//! A spec made when something is released and applied when it arrives, as
//! `MakeOutgoingSpec` of Unreal and the application of its handle.

use super::apply::{TagValues, keep, mapped};
use super::{names, on_entity, tag_of};
use crate::report::report;
use crate::{AbilitySystemComponent, with_world};
use gas_core::effects::{ApplicationStatus, EffectSpec};
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::world::World;
use godot::prelude::*;

/// One application of an effect, made ready to be sent later: what the effect
/// reads of its source was read when it was made, what it reads of a target is
/// read at each application. A graph holds it as it holds any object; it is
/// not saved.
#[derive(GodotClass)]
#[class(no_init, base=RefCounted)]
pub struct GasSpec {
    spec: EffectSpec,
}

#[godot_api]
impl GasSpec {
    /// The number the applications made from here on bring under `tag`.
    /// `false`, changing nothing, for a tag nobody declared or a value that is
    /// not finite.
    #[func]
    pub fn set_by_caller(&mut self, tag: StringName, value: f64) -> bool {
        if !value.is_finite() {
            report(&[
                "GAS_Core: the value under ",
                &tag.to_string(),
                " is not a finite number.",
            ]);
            return false;
        }
        match with_world(|world| tag_of(world, &tag)) {
            Ok(Some(id)) => self.spec.set_by_caller(id, value),
            Ok(None) => false,
            Err(error) => {
                report(&["GAS_Core: ", error.reason()]);
                false
            }
        }
    }
}

/// The spec of the named effect as `from` sends it now, or none after saying why.
fn outgoing(
    world: &mut World,
    library: &Library,
    from: EntityId,
    (name, level): (&StringName, f64),
) -> Option<EffectSpec> {
    let Some(definition) = names::effect(library, name) else {
        report(&["GAS_Core: no effect is named ", &name.to_string()]);
        return None;
    };
    let made = world.make_outgoing_spec(from, &definition, level);
    if made.is_none() {
        report(&[
            "GAS_Core: the source holds no attribute that ",
            &name.to_string(),
            " reads of it.",
        ]);
    }
    made
}

impl AbilitySystemComponent {
    /// Applies what `spec` holds to `to`. Its source is told, as when it
    /// applies an effect itself, while it is still there.
    fn send(&self, world: &mut World, spec: &Gd<GasSpec>, to: EntityId) -> bool {
        // Sent from a copy: a handler told by the application may send the
        // same spec again.
        let kept = self.spare.take();
        let mut sent = {
            let held = spec.bind();
            match kept {
                Some(mut kept) => {
                    kept.clone_from(&held.spec);
                    kept
                }
                None => held.spec.clone(),
            }
        };
        let result = match sent.source.filter(|&source| world.contains(source)) {
            Some(source) => world.apply_spec_to_target(source, &mut sent, to),
            None => world.apply_spec(to, &mut sent),
        };
        keep(&self.spare, world, sent);
        result.status == ApplicationStatus::Success
    }
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Makes a spec of an effect of the library with this entity as its source,
    /// reading now what the effect reads of it. Nothing is applied. Nothing is
    /// given, and why is said, for an effect nobody declared or a source without
    /// an attribute the effect reads.
    #[func]
    pub fn make_effect_spec(&self, name: StringName, level: f64) -> Option<Gd<GasSpec>> {
        let mut made = None;
        on_entity(self, |world, library, entity| {
            made = outgoing(world, library, entity, (&name, level));
            made.is_some()
        });
        made.map(|spec| Gd::from_object(GasSpec { spec }))
    }

    /// As `make_effect_spec`, with every number of `values` under the tag that
    /// is its key, as `apply_effect_with_values` reads them.
    #[func]
    pub fn make_effect_spec_with_values(
        &self,
        name: StringName,
        level: f64,
        values: TagValues,
    ) -> Option<Gd<GasSpec>> {
        let mut made = None;
        on_entity(self, |world, library, entity| {
            let Some(brought) = mapped(world, &values.0) else {
                return false;
            };
            made = outgoing(world, library, entity, (&name, level)).map(|mut spec| {
                for (tag, value) in brought {
                    spec.set_by_caller(tag, value);
                }
                spec
            });
            made.is_some()
        });
        made.map(|spec| Gd::from_object(GasSpec { spec }))
    }

    /// Applies a spec to this entity.
    #[func]
    pub fn apply_effect_spec(&self, spec: Gd<GasSpec>) -> bool {
        on_entity(self, |world, _, entity| self.send(world, &spec, entity))
    }

    /// Applies a spec to another entity.
    #[func]
    pub fn apply_effect_spec_to(
        &self,
        target: Gd<AbilitySystemComponent>,
        spec: Gd<GasSpec>,
    ) -> bool {
        let Some(to) = self.entity_of(&target) else {
            return false;
        };
        on_entity(self, |world, _, _| self.send(world, &spec, to))
    }
}
