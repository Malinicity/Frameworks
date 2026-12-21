//! Where the effect that another application would join is, without looking at the others.
//!
//! Derived from `Entity::effects`, which keeps the order, the state and the ownership. An entry
//! is the key of an effect that stacks and where it is; the entries are kept in the order of
//! their key and then of their position, so that the first one of a key is the first effect of
//! the list that has it. Nothing here is a copy of an effect or of a magnitude.

use super::entity::Entity;
use crate::effects::{ActiveEffect, StackingType};
use crate::identity::EntityId;
use std::rc::Rc;

/// The definition by address (never read through, never kept past the effect that holds it),
/// whether the effect ticks, and the source when each source has a stack of its own.
pub(super) type StackKey = (usize, bool, Option<EntityId>);

pub(super) fn key_of(active: &ActiveEffect) -> Option<StackKey> {
    let stacking = &active.spec.definition.stacking;
    if stacking.kind == StackingType::None {
        return None;
    }
    let source = match stacking.kind {
        StackingType::AggregateBySource => active.spec.source,
        _ => None,
    };
    Some((
        Rc::as_ptr(&active.spec.definition).addr(),
        active.is_periodic(),
        source,
    ))
}

impl Entity {
    /// The effect at `position` was just added to the list.
    pub(super) fn index_added(&mut self, position: usize) {
        for entry in &mut self.stacks {
            if usize::from(entry.1) >= position {
                entry.1 += 1;
            }
        }
        let definition = self
            .effects
            .get(position)
            .map(|active| Rc::clone(&active.spec.definition));
        let member = |test: fn(&crate::effects::EffectDefinition) -> bool| {
            definition.as_deref().is_some_and(test)
        };
        shift_up(
            &mut self.immunes,
            position,
            member(|held| held.immunity().is_some()),
        );
        shift_up(
            &mut self.needy,
            position,
            member(|held| held.has_requirements()),
        );
        let key = self.effects.get(position).and_then(key_of);
        if let (Some(key), Ok(position)) = (key, u16::try_from(position)) {
            let at = self.stacks.partition_point(|held| *held < (key, position));
            self.stacks.insert(at, (key, position));
        }
    }

    /// The effect at `position` was just taken off the list.
    pub(super) fn index_removed(&mut self, position: usize) {
        shift_down(&mut self.immunes, position);
        shift_down(&mut self.needy, position);
        self.stacks.retain(|entry| usize::from(entry.1) != position);
        for entry in &mut self.stacks {
            if usize::from(entry.1) > position {
                entry.1 -= 1;
            }
        }
    }

    /// The first effect of the list that an application with this key would join.
    pub(super) fn stack_at(&self, key: StackKey) -> Option<usize> {
        let at = self.stacks.partition_point(|held| held.0 < key);
        match self.stacks.get(at) {
            Some(entry) if entry.0 == key => Some(usize::from(entry.1)),
            _ => None,
        }
    }
}

/// Open room at `position` in a sorted list of positions, and put it in when `member`.
fn shift_up(list: &mut Vec<u16>, position: usize, member: bool) {
    for held in list.iter_mut() {
        if usize::from(*held) >= position {
            *held += 1;
        }
    }
    if let (true, Ok(position)) = (member, u16::try_from(position)) {
        let at = list.partition_point(|held| *held < position);
        list.insert(at, position);
    }
}

/// Take `position` out of a sorted list of positions and close the gap.
fn shift_down(list: &mut Vec<u16>, position: usize) {
    list.retain(|held| usize::from(*held) != position);
    for held in list.iter_mut() {
        if usize::from(*held) > position {
            *held -= 1;
        }
    }
}
