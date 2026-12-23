//! What was added to an entity by one source, and so what takes it away.
//!
//! A receipt is spent once: undoing it or committing it consumes it, and it
//! cannot be copied, so the right to take something away cannot be used twice.

use gas_core::effects::{Component, DurationPolicy, EffectDefinition, EffectRefusal, StackingType};
use gas_core::identity::{AbilityHandle, EffectHandle, EntityId};
use gas_core::tags::{TagChange, TagId};
use gas_core::world::{
    AbilityDefinition, ActivationPolicy, Derived, GrantOptions, GrantSource, RemovalPolicy, World,
};
use std::rc::Rc;

/// The tags, abilities and effects one source put on an entity.
#[derive(Debug)]
pub struct Grants {
    owner: EntityId,
    /// The life of the entity they were put on: a reset takes them all.
    life: Option<u64>,
    abilities: Vec<AbilityHandle>,
    effects: Vec<EffectHandle>,
    tags: Vec<TagId>,
}

/// How long what a bundle brings is meant to stay.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// Worn: everything is taken away again, so every effect must be reversible.
    Worn,
    /// Paid for good: reversible effects first, then at most one instant effect,
    /// and nothing after it that could fail.
    Reward,
}

/// What a source brings.
pub struct Bundle<'a> {
    pub kind: Kind,
    /// Names the source of the abilities.
    pub source: &'a Rc<str>,
    pub tags: &'a [TagId],
    pub abilities: &'a [Rc<AbilityDefinition>],
    pub effects: &'a [Rc<EffectDefinition>],
    /// Values handed to the effects as magnitudes set by the caller, by tag.
    pub by_caller: &'a [(TagId, f64)],
}

/// Why a bundle was not brought.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GrantRefusal {
    /// The bundle cannot be taken away again or has an order that cannot be undone.
    /// Nothing was touched.
    InvalidBundle,
    /// A step was refused and what was done before it was undone.
    Refused,
    /// A step was refused and something done before it could not be undone.
    RollbackFailed,
}

/// Something that is still there could not be taken away. The receipt of what is
/// left comes back, to try again.
#[derive(Debug)]
pub struct UndoError {
    left: Grants,
}

impl UndoError {
    /// What could not be taken away.
    #[must_use]
    pub fn into_remaining(self) -> Grants {
        self.left
    }
}

/// Whether an effect leaves nothing behind that a handle cannot take away.
fn reversible(effect: &EffectDefinition) -> bool {
    effect.components.iter().all(|component| {
        !matches!(
            component,
            Component::RemoveOther(_)
                | Component::Additional(_)
                | Component::Custom(_)
                | Component::CancelAbilities(_)
                | Component::GrantAbilities(_)
        )
    })
}

/// Whether an effect can be worn: it lasts until removed, merges with nothing,
/// shows no cue and does nothing but hold its modifiers and tags.
pub(super) fn wearable(effect: &EffectDefinition) -> bool {
    effect.policy == DurationPolicy::Infinite
        && effect.stacking.kind == StackingType::None
        && effect.cues.is_empty()
        && effect.period == 0.0
        && effect.period_magnitude.is_none()
        && effect.executions.is_empty()
        && effect.event_tags.is_empty()
        && reversible(effect)
}

/// Whether an effect stays on the entity until its handle takes it away.
fn persistent(effect: &EffectDefinition) -> bool {
    effect.policy != DurationPolicy::Instant
}

impl Grants {
    /// A receipt of nothing, for an item that brings nothing.
    pub(super) fn none(owner: EntityId) -> Self {
        Self::empty(owner)
    }

    fn empty(owner: EntityId) -> Self {
        Self {
            owner,
            life: None,
            abilities: Vec::new(),
            effects: Vec::new(),
            tags: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.abilities.is_empty() && self.effects.is_empty() && self.tags.is_empty()
    }

    /// Whether the entity still is the one it was when this was brought, not one reset since.
    fn current(&self, world: &World) -> bool {
        world.life(self.owner) == self.life
    }

    /// Tell a save what this receipt brought, which is brought again after a load.
    pub(super) fn report(&self, world: &World, into: &mut Derived) {
        if !self.current(world) {
            return;
        }
        for &handle in &self.abilities {
            into.ability(handle);
        }
        for &handle in &self.effects {
            into.effect(handle);
        }
        for &tag in &self.tags {
            into.tag(tag);
        }
    }

    /// Whether `bundle` can be brought and, if it is worn, taken away again.
    /// Nothing is touched.
    pub fn validate(bundle: &Bundle<'_>) -> Result<(), GrantRefusal> {
        let kept = |effect: &Rc<EffectDefinition>| match bundle.kind {
            Kind::Worn => wearable(effect),
            Kind::Reward => !persistent(effect) || (reversible(effect) && merges_nothing(effect)),
        };
        if !bundle.effects.iter().all(kept) {
            return Err(GrantRefusal::InvalidBundle);
        }
        // An instant effect cannot be taken back: it is the last step or it is not allowed.
        let instants = bundle.effects.iter().filter(|e| !persistent(e)).count();
        let last_is_instant = bundle.effects.last().is_some_and(|e| !persistent(e));
        if instants > 1 || (instants == 1 && !last_is_instant) {
            return Err(GrantRefusal::InvalidBundle);
        }
        // An ability that starts on its own can do what nothing takes back.
        let starts = |ability: &Rc<AbilityDefinition>| {
            ability.activation_policy == ActivationPolicy::OnGranted
        };
        if bundle.abilities.iter().any(starts) {
            return Err(GrantRefusal::InvalidBundle);
        }
        Ok(())
    }

    /// Whether every effect and ability it brought is still on the entity.
    pub(super) fn standing(&self, world: &World) -> bool {
        (self.is_empty() || self.current(world))
            && self
                .effects
                .iter()
                .all(|handle| world.effect(*handle).is_some())
            && self
                .abilities
                .iter()
                .all(|handle| world.ability(*handle).is_some())
    }

    /// The tags it holds on the entity now, once per hold: those it added and those its effects
    /// grant.
    pub(super) fn held_tags<'a>(&'a self, world: &'a World) -> impl Iterator<Item = TagId> + 'a {
        let granted = self
            .effects
            .iter()
            .filter_map(|handle| world.effect(*handle))
            .filter(|effect| !effect.inhibited())
            .flat_map(|effect| effect.granted_tags());
        let held = if self.current(world) {
            &self.tags[..]
        } else {
            &[]
        };
        held.iter().chain(granted).copied()
    }

    /// Takes away exactly what was added, last first. What is already gone is
    /// as good; what is still there and stays is an error that holds its receipt.
    pub fn undo(mut self, world: &mut World) -> Result<(), UndoError> {
        // A reset took it all. A tag of the same name that is there now is someone else's.
        if !self.current(world) {
            return Ok(());
        }
        let mut left = Self::empty(self.owner);
        left.life = self.life;
        while let Some(handle) = self.effects.pop() {
            match world.remove_effect(handle, None) {
                Ok(()) | Err(EffectRefusal::HandleNotFound) => {}
                Err(_) => left.effects.push(handle),
            }
        }
        while let Some(handle) = self.abilities.pop() {
            // A handle that is stale names nothing alive: it is gone.
            if world.ability(handle).is_some()
                && world
                    .remove_ability(handle, RemovalPolicy::CancelImmediately)
                    .is_err()
            {
                left.abilities.push(handle);
            }
        }
        while let Some(tag) = self.tags.pop() {
            if matches!(world.remove_tag(self.owner, tag), TagChange::Refused) {
                left.tags.push(tag);
            }
        }
        if left.effects.is_empty() && left.abilities.is_empty() && left.tags.is_empty() {
            Ok(())
        } else {
            left.effects.reverse();
            left.abilities.reverse();
            left.tags.reverse();
            Err(UndoError { left })
        }
    }

    /// The bundle is paid for good: nothing will take it away, and the receipt is spent.
    pub fn commit_permanent(self) {
        drop(self);
    }

    /// Adds the whole bundle, or nothing: a refused step undoes the ones before it.
    pub fn bring(
        world: &mut World,
        owner: EntityId,
        bundle: &Bundle<'_>,
    ) -> Result<Self, GrantRefusal> {
        Self::validate(bundle)?;
        let mut done = Self::empty(owner);
        done.life = world.life(owner);
        for tag in bundle.tags {
            match world.add_tag(owner, *tag) {
                TagChange::Refused => return done.fail(world),
                // Nothing was added: it is not ours to take away.
                TagChange::None => {}
                _ => done.tags.push(*tag),
            }
        }
        for definition in bundle.abilities {
            let options = GrantOptions {
                source: Some(GrantSource::Named(Rc::clone(bundle.source))),
                ..GrantOptions::default()
            };
            match world.grant(owner, definition, options) {
                Ok(handle) => done.abilities.push(handle),
                Err(_) => return done.fail(world),
            }
        }
        for definition in bundle.effects {
            let mut spec = world.make_spec(Some(owner), definition, 1.0);
            for (tag, value) in bundle.by_caller {
                spec.set_by_caller(*tag, *value);
            }
            let applied = world.apply_spec(owner, &mut spec);
            if !applied.is_ok() {
                return done.fail(world);
            }
            match (persistent(definition), applied.handle) {
                (true, Some(handle)) => done.effects.push(handle),
                // A lasting effect that left nothing to take away is a step that failed.
                (true, None) => return done.fail(world),
                // An instant effect leaves no handle, and it is the last step.
                (false, _) => {}
            }
        }
        Ok(done)
    }

    fn fail(self, world: &mut World) -> Result<Self, GrantRefusal> {
        match self.undo(world) {
            Ok(()) => Err(GrantRefusal::Refused),
            Err(_) => Err(GrantRefusal::RollbackFailed),
        }
    }
}

/// An effect that merges into another application would give back a handle that
/// is not its own: only one that keeps apart is brought.
fn merges_nothing(effect: &EffectDefinition) -> bool {
    effect.stacking.kind == StackingType::None
}
