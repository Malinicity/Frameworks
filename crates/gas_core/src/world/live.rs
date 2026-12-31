//! Contributions that follow what they were computed from.

use super::{Notice, World, lend};
use crate::attributes::stack_scaled;
use crate::effects::{CaptureActor, CaptureDefinition, CapturePolicy, WriteMode};
use crate::identity::{AttributeId, EffectHandle, EntityId};
use crate::magnitudes::{Magnitude, MagnitudeContext};
use std::rc::Rc;

const MAX_LIVE_DEPTH: u32 = 64;

/// One modifier that is computed again when its input moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    target: EntityId,
    handle: EffectHandle,
    modifier: usize,
    /// None for what `invalidate` tells a custom calculation about.
    observed: Option<(EntityId, AttributeId)>,
}

/// The attribute whose change moves `read`: none for a snapshot, or without the
/// source it reads.
fn followed(
    read: &CaptureDefinition,
    source: Option<EntityId>,
    target: EntityId,
) -> Option<(EntityId, AttributeId)> {
    if read.policy != CapturePolicy::Live {
        return None;
    }
    let entity = match read.actor {
        CaptureActor::Source => source?,
        CaptureActor::Target => target,
    };
    Some((entity, read.attribute.attribute))
}

impl World {
    pub(super) fn create_bindings(&mut self, target: EntityId, handle: EffectHandle) {
        let Some(active) = self.effect(handle) else {
            return;
        };
        if !active.attached || WriteMode::of(active.spec()) != WriteMode::Contribution {
            return;
        }
        let spec = Rc::clone(&active.spec);
        for (modifier, authored) in spec.definition.modifiers.iter().enumerate() {
            let binding = |observed| Binding {
                target,
                handle,
                modifier,
                observed,
            };
            match &authored.magnitude {
                Magnitude::Custom(custom) => {
                    self.bind(binding(None));
                    let written = (target, authored.attribute.attribute);
                    for read in custom.calculation.required_captures() {
                        // Following the attribute it writes would never settle.
                        let observed = followed(read, spec.source, target);
                        if let Some(observed) = observed.filter(|held| *held != written) {
                            self.bind(binding(Some(observed)));
                        }
                    }
                }
                Magnitude::AttributeBased(based) => {
                    if let Some(observed) = followed(&based.capture, spec.source, target) {
                        self.bind(binding(Some(observed)));
                    }
                }
                Magnitude::Scalable(_) | Magnitude::SetByCaller(_) => {}
            }
        }
    }

    fn bind(&mut self, binding: Binding) {
        if !self.bindings.contains(&binding) {
            self.bindings.push(binding);
        }
    }

    pub(super) fn drop_bindings(&mut self, handle: EffectHandle) {
        self.bindings.retain(|binding| binding.handle != handle);
    }

    pub(super) fn observed_changed(&mut self, entity: EntityId, attribute: AttributeId) {
        self.reevaluate_where(|binding| binding.observed == Some((entity, attribute)));
    }

    /// The inputs of the custom magnitudes of an effect moved.
    pub fn invalidate(&mut self, handle: EffectHandle) {
        self.reevaluate_where(|binding| binding.handle == handle && binding.observed.is_none());
    }

    fn reevaluate_where(&mut self, wanted: impl Fn(&Binding) -> bool) {
        if !self.bindings.iter().any(&wanted) {
            return;
        }
        // Following one can reevaluate others: each takes a list of its own.
        let mut waiting = lend(&mut self.scratch.followed);
        waiting.extend(self.bindings.iter().copied().filter(|held| wanted(held)));
        for binding in waiting.drain(..) {
            self.follow(binding);
        }
        self.scratch.followed.push(waiting);
    }

    fn follow(&mut self, binding: Binding) {
        let gone = binding
            .observed
            .is_some_and(|(entity, _)| self.entity(entity).is_none())
            || self
                .effect(binding.handle)
                .and_then(|active| active.spec.source)
                .is_some_and(|source| self.entity(source).is_none());
        if gone {
            self.bindings.retain(|held| *held != binding);
            return;
        }
        if !self.bindings.contains(&binding) {
            return;
        }
        let target = binding.target;
        let Some(held) = self.entity_mut(target) else {
            return;
        };
        if held.live_depth >= MAX_LIVE_DEPTH {
            let attribute = held
                .effect(binding.handle)
                .and_then(|active| active.spec.definition.modifiers.get(binding.modifier))
                .map(|modifier| modifier.attribute.attribute);
            if let Some(attribute) = attribute {
                self.emit(target, Notice::MagnitudeCycle(attribute));
            }
            return;
        }
        held.live_depth += 1;
        self.settle_magnitude(binding);
        if let Some(held) = self.entity_mut(target) {
            held.live_depth = held.live_depth.saturating_sub(1);
        }
    }

    /// The number the modifier of a binding is worth now.
    fn live_reading(&self, binding: Binding) -> Option<f64> {
        let held = self.entity(binding.target)?;
        let active = held.effect(binding.handle)?;
        let spec = &active.spec;
        let modifier = spec.definition.modifiers.get(binding.modifier)?;
        let resolved = modifier
            .magnitude
            .resolve(&MagnitudeContext {
                level: spec.level,
                captures: &spec.captures,
                callers: &spec.callers,
                source_tags: spec.source_tags(),
                table: &self.table,
                source: spec
                    .source
                    .and_then(|source| self.entity(source))
                    .map(|source| &source.attributes),
                target: Some(&held.attributes),
                target_tags: Some(&held.tags),
            })
            .ok()?;
        Some(if spec.definition.stacking.factor_in_stack_count {
            stack_scaled(
                resolved,
                f64::from(active.stack_count),
                modifier.operation,
                held.attributes.profile(),
            )
        } else {
            resolved
        })
    }

    fn settle_magnitude(&mut self, binding: Binding) {
        let Some(magnitude) = self.live_reading(binding) else {
            return;
        };
        let Some(held) = self.entity_mut(binding.target) else {
            return;
        };
        let Some(index) = held.position(binding.handle) else {
            return;
        };
        let Some(active) = held.effects.get_mut(index).filter(|active| active.attached) else {
            return;
        };
        let modifier = binding.modifier as u32;
        let Some(contribution) = active
            .contributions
            .iter_mut()
            .find(|contribution| contribution.modifier_index == modifier)
        else {
            return;
        };
        contribution.magnitude = magnitude;
        held.attributes
            .set_magnitude(active.order, modifier, magnitude);
        let spec = Rc::clone(&active.spec);
        self.recompose_and_publish(binding.target, Some(&spec));
    }
}
