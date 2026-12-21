//! The components of an effect that act: chances, requirements and the
//! hooks a game registers.

use super::World;
use super::ability::PreparedGrant;
use crate::effects::{Component, EffectDefinition, EffectSpec, HookId};
use crate::identity::{EffectHandle, EntityId};
use std::rc::Rc;

/// The methods of a game's own component.
pub trait EffectHooks {
    /// Whether the definition is legal for this component.
    fn validate(&self, _definition: &EffectDefinition) -> bool {
        true
    }

    /// False when a second one on a definition would never be read.
    fn allows_duplicates(&self) -> bool {
        true
    }

    fn can_apply(&self, _world: &World, _target: EntityId, _spec: &EffectSpec) -> bool {
        true
    }

    /// Get ready to apply; false refuses.
    fn prepare(&self, _world: &World, _target: EntityId, _spec: &EffectSpec) -> bool {
        true
    }

    /// Undo `prepare` for an application that was refused.
    fn discard(&self, _world: &World, _target: EntityId, _spec: &EffectSpec) {}

    fn applied(
        &self,
        _world: &mut World,
        _target: EntityId,
        _handle: Option<EffectHandle>,
        _spec: &Rc<EffectSpec>,
    ) {
    }

    fn executed(
        &self,
        _world: &mut World,
        _target: EntityId,
        _handle: EffectHandle,
        _spec: &Rc<EffectSpec>,
    ) {
    }

    fn removed(
        &self,
        _world: &mut World,
        _target: EntityId,
        _handle: Option<EffectHandle>,
        _spec: &Rc<EffectSpec>,
    ) {
    }
}

impl World {
    pub fn register_hooks(&mut self, id: HookId, hooks: Rc<dyn EffectHooks>) {
        self.hooks.retain(|entry| entry.0 != id);
        self.hooks.push((id, hooks));
    }

    pub(super) fn hooks_of(&self, id: HookId) -> Option<Rc<dyn EffectHooks>> {
        self.hooks
            .iter()
            .find(|entry| entry.0 == id)
            .map(|entry| Rc::clone(&entry.1))
    }

    /// Every custom component is registered and accepts the definition.
    pub(super) fn custom_components_hold(&self, definition: &EffectDefinition) -> bool {
        definition
            .components
            .iter()
            .enumerate()
            .all(|(index, component)| {
                let Component::Custom(id) = component else {
                    return true;
                };
                self.hooks_of(*id).is_some_and(|hooks| {
                    hooks.validate(definition)
                        && (hooks.allows_duplicates()
                            || !definition.components.iter().take(index).any(
                                |earlier| matches!(earlier, Component::Custom(held) if held == id),
                            ))
                })
            })
    }

    /// The hooks of the custom components of a spec, in order.
    fn custom<'a>(&self, spec: &'a EffectSpec) -> impl Iterator<Item = HookId> + 'a {
        spec.definition
            .components
            .iter()
            .filter_map(|component| match component {
                Component::Custom(id) => Some(*id),
                _ => None,
            })
    }

    /// Ask every component, in the order authored, the first refusal ending.
    /// The answer is what has been made ready to grant.
    pub(super) fn components_allow(
        &mut self,
        target: EntityId,
        spec: &EffectSpec,
        stacking_on: Option<EffectHandle>,
    ) -> Option<Vec<PreparedGrant>> {
        let definition = Rc::clone(&spec.definition);
        for component in &definition.components {
            let allowed = match component {
                Component::Requirements {
                    application,
                    removal,
                    ..
                } => self.entity(target).is_some_and(|held| {
                    (removal.is_empty() || !removal.matches(&held.tags))
                        && application.matches(&held.tags)
                }),
                Component::Chance(chance) => {
                    *chance >= 1.0 || (*chance > 0.0 && self.random.randf() < *chance)
                }
                Component::Custom(id) => self
                    .hooks_of(*id)
                    .is_some_and(|hooks| hooks.can_apply(self, target, spec)),
                _ => true,
            };
            if !allowed {
                return None;
            }
        }
        if stacking_on.is_some() {
            return Some(Vec::new());
        }
        let grants = self.prepare_grants(target, spec)?;
        for (prepared, id) in self.custom(spec).enumerate() {
            if !self
                .hooks_of(id)
                .is_some_and(|hooks| hooks.prepare(self, target, spec))
            {
                for id in self.custom(spec).take(prepared) {
                    if let Some(hooks) = self.hooks_of(id) {
                        hooks.discard(self, target, spec);
                    }
                }
                return None;
            }
        }
        Some(grants)
    }

    pub(super) fn discard_prepared(&mut self, target: EntityId, spec: &EffectSpec) {
        for id in self.custom(spec) {
            if let Some(hooks) = self.hooks_of(id) {
                hooks.discard(self, target, spec);
            }
        }
    }

    pub(super) fn component_applied(
        &mut self,
        target: EntityId,
        spec: &Rc<EffectSpec>,
        handle: Option<EffectHandle>,
        grants: Vec<PreparedGrant>,
    ) {
        for id in self.custom(spec) {
            if let Some(hooks) = self.hooks_of(id) {
                hooks.applied(self, target, handle, spec);
            }
        }
        self.ability_components_applied(target, spec, handle, grants);
    }

    pub(super) fn component_executed(
        &mut self,
        target: EntityId,
        spec: &Rc<EffectSpec>,
        handle: EffectHandle,
    ) {
        for id in self.custom(spec) {
            if let Some(hooks) = self.hooks_of(id) {
                hooks.executed(self, target, handle, spec);
            }
        }
    }

    pub(super) fn component_removed(
        &mut self,
        target: EntityId,
        active: &crate::effects::ActiveEffect,
    ) {
        let spec = Rc::clone(&active.spec);
        for id in self.custom(&spec) {
            if let Some(hooks) = self.hooks_of(id) {
                hooks.removed(self, target, active.handle, &spec);
            }
        }
        self.ability_components_removed(active);
    }
}
