//! The handles a component issues for what it holds.

use super::EntityId;
use std::num::NonZeroI64;

/// One guess of one peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PredictionKey {
    pub peer: i64,
    pub value: NonZeroI64,
}

/// Counts up from one and never gives a number twice.
#[derive(Debug, Default)]
pub struct Sequence {
    issued: u64,
}

impl Iterator for Sequence {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        self.issued = self.issued.checked_add(1)?;
        Some(self.issued)
    }
}

/// Names one run of an ability. An entity never gives a number twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActivationId(u64);

impl ActivationId {
    pub fn new(number: u64) -> Self {
        Self(number)
    }

    pub fn value(self) -> u64 {
        self.0
    }
}

/// Names a task one entity waits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskId {
    entity: EntityId,
    id: u64,
}

impl TaskId {
    pub fn entity(self) -> EntityId {
        self.entity
    }
}

/// Names a cue that plays until it is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CueHandle {
    entity: EntityId,
    id: u64,
}

impl CueHandle {
    pub fn entity(self) -> EntityId {
        self.entity
    }
}

/// Names a granted ability of one entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AbilityHandle {
    entity: EntityId,
    id: u64,
}

/// Names an active effect of one entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectHandle {
    entity: EntityId,
    id: u64,
}

impl AbilityHandle {
    pub fn entity(self) -> EntityId {
        self.entity
    }

    /// The number it was granted under, for a person to type.
    pub fn number(self) -> u64 {
        self.id
    }
}

impl EffectHandle {
    pub fn entity(self) -> EntityId {
        self.entity
    }

    /// Its number within its entity, which never comes back.
    pub(crate) fn number(self) -> u64 {
        self.id
    }
}

/// The issuer of one entity. Closed, it issues nothing and owns nothing.
#[derive(Debug)]
pub struct Handles {
    owner: EntityId,
    sequence: Sequence,
    closed: bool,
}

impl Handles {
    pub(crate) fn new(owner: EntityId) -> Self {
        Self {
            owner,
            sequence: Sequence::default(),
            closed: false,
        }
    }

    fn issue(&mut self) -> Option<u64> {
        if self.closed {
            return None;
        }
        self.sequence.next()
    }

    pub fn ability(&mut self) -> Option<AbilityHandle> {
        let id = self.issue()?;
        Some(AbilityHandle {
            entity: self.owner,
            id,
        })
    }

    pub fn task(&mut self) -> Option<TaskId> {
        let entity = self.owner;
        self.issue().map(|id| TaskId { entity, id })
    }

    pub fn cue(&mut self) -> Option<CueHandle> {
        let entity = self.owner;
        self.issue().map(|id| CueHandle { entity, id })
    }

    pub fn effect(&mut self) -> Option<EffectHandle> {
        let id = self.issue()?;
        Some(EffectHandle {
            entity: self.owner,
            id,
        })
    }

    pub fn owns_ability(&self, handle: AbilityHandle) -> bool {
        !self.closed && handle.entity == self.owner
    }

    pub fn owns_effect(&self, handle: EffectHandle) -> bool {
        !self.closed && handle.entity == self.owner
    }

    pub fn close(&mut self) {
        self.closed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::{EntityId, Handles};
    use crate::identity::EntitySlots;

    fn two() -> Option<(EntityId, EntityId)> {
        let mut slots = EntitySlots::with_capacity(2)?;
        Some((slots.allocate()?, slots.allocate()?))
    }

    #[test]
    fn rejects_stale_and_foreign_handles() {
        let Some((one, other)) = two() else {
            panic!("two slots were declared");
        };
        let mut handles = Handles::new(one);
        let mut foreign = Handles::new(other);
        let (Some(ability), Some(effect)) = (handles.ability(), handles.effect()) else {
            panic!("a fresh component issues handles");
        };
        assert!(handles.owns_ability(ability) && handles.owns_effect(effect));
        assert!(!foreign.owns_ability(ability) && !foreign.owns_effect(effect));
        assert_eq!(ability.entity(), one);
        assert_ne!(foreign.ability(), Some(ability));
        handles.close();
        assert!(!handles.owns_ability(ability) && !handles.owns_effect(effect));
        assert_eq!(handles.ability(), None);
        assert_eq!(handles.effect(), None);
    }

    /// The first handle of one world is not the first handle of another.
    #[test]
    fn the_same_sequence_in_two_worlds_gives_different_handles() {
        let (Some((a, _)), Some((b, _))) = (two(), two()) else {
            panic!("two issuers were available");
        };
        let (mut first, mut second) = (Handles::new(a), Handles::new(b));
        let (Some(from_a), Some(from_b)) = (first.ability(), second.ability()) else {
            panic!("a fresh component issues handles");
        };
        assert_ne!(from_a, from_b);
        assert!(!second.owns_ability(from_a) && !first.owns_ability(from_b));
    }
}
