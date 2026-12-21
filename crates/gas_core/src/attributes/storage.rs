//! The values one entity holds and the modifiers standing on them.

use super::dependencies::Row;
use super::write::BaseWrite;
use super::{
    AttributeError, AttributeRules, Contribution, Profile, SetDefinition, SetHandle, SetId,
};
use crate::identity::AttributeId;
use std::rc::Rc;

/// An attribute, named by its set when two sets declare it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AttributeRef {
    pub set: Option<SetId>,
    pub attribute: AttributeId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub base: f64,
    pub current: f64,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Slot {
    pub id: AttributeId,
    pub set: SetHandle,
    /// Tells a slot from a later one of the same attribute.
    pub storage: u64,
    pub base: f64,
    pub current: f64,
    pub meta: bool,
    pub base_revision: u64,
    pub current_revision: u64,
    /// `current` is what the authority said, not what composes here.
    pub replicated: bool,
}

impl Slot {
    pub fn write_base(&mut self, value: f64) {
        self.base = value;
        self.base_revision += 1;
        self.replicated = false;
    }

    pub fn write_current(&mut self, value: f64) {
        self.current = value;
        self.current_revision += 1;
    }
}

#[derive(Debug)]
struct HeldSet {
    handle: SetHandle,
    name: SetId,
    rules: Rc<dyn AttributeRules>,
}

#[derive(Debug)]
pub struct Attributes {
    pub(super) slots: Vec<Slot>,
    sets: Vec<HeldSet>,
    /// Ordered by attribute, and by arrival within one.
    contributions: Vec<Contribution>,
    contribution_capacity: usize,
    pub(super) bounds: Vec<(AttributeId, AttributeId)>,
    profile: Profile,
    /// Working storage of the plan and of batches, reserved up front.
    pub(super) rows: Vec<Row>,
    pub(super) order: Vec<usize>,
    pub(super) writes: Vec<BaseWrite>,
    issued: u64,
}

impl Attributes {
    /// Room for `attributes` values and `contributions` modifiers on them.
    pub fn with_capacity(attributes: usize, contributions: usize) -> Self {
        Self {
            slots: Vec::with_capacity(attributes),
            sets: Vec::new(),
            contributions: Vec::with_capacity(contributions),
            contribution_capacity: contributions,
            bounds: Vec::with_capacity(attributes),
            profile: Profile::Native,
            rows: Vec::with_capacity(attributes),
            order: Vec::with_capacity(attributes),
            writes: Vec::with_capacity(attributes),
            issued: 0,
        }
    }

    /// Take a set, each value starting at its base. A base that is not a
    /// number starts at zero and is reported.
    pub fn adopt(
        &mut self,
        set: &SetDefinition,
        mut refused: impl FnMut(AttributeId),
    ) -> Result<SetHandle, AttributeError> {
        if self.slots.len() + set.attributes.len() > self.slots.capacity() {
            return Err(AttributeError::Full);
        }
        self.issued += 1;
        let handle = SetHandle(self.issued);
        self.sets.push(HeldSet {
            handle,
            name: set.name,
            rules: Rc::clone(&set.rules),
        });
        for declared in &set.attributes {
            let base = if declared.base.is_finite() {
                declared.base
            } else {
                refused(declared.id);
                0.0
            };
            self.issued += 1;
            self.slots.push(Slot {
                id: declared.id,
                set: handle,
                storage: self.issued,
                base,
                current: base,
                meta: declared.meta,
                base_revision: 0,
                current_revision: 0,
                replicated: false,
            });
        }
        self.read_bounds();
        Ok(handle)
    }

    pub(crate) fn holds_set(&self, name: SetId) -> bool {
        self.sets.iter().any(|set| set.name == name)
    }

    /// Drop a set and its values. Modifiers stay: they name attributes.
    pub fn release(&mut self, handle: SetHandle) -> bool {
        let Some(index) = self.sets.iter().position(|set| set.handle == handle) else {
            return false;
        };
        self.sets.remove(index);
        self.slots.retain(|slot| slot.set != handle);
        self.read_bounds();
        true
    }

    /// Each attribute that may not exceed another, with that other one.
    pub(crate) fn dependent_bounds(&self) -> impl Iterator<Item = (AttributeId, AttributeId)> + '_ {
        self.bounds.iter().copied()
    }

    fn read_bounds(&mut self) {
        self.bounds.clear();
        for set in &self.sets {
            for &(held, limit) in set.rules.dependent_upper_bounds() {
                match self.bounds.iter_mut().find(|bound| bound.0 == held) {
                    Some(bound) => bound.1 = limit,
                    None => self.bounds.push((held, limit)),
                }
            }
        }
    }

    pub(super) fn rules(&self, set: SetHandle) -> Option<&dyn AttributeRules> {
        self.sets
            .iter()
            .find(|held| held.handle == set)
            .map(|held| &*held.rules)
    }

    /// The first declaration of an attribute, which a bare name means.
    pub(super) fn position(&self, id: AttributeId) -> Option<usize> {
        self.slots.iter().position(|slot| slot.id == id)
    }

    pub(super) fn slot(&self, id: AttributeId) -> Option<&Slot> {
        self.slots.get(self.position(id)?)
    }

    pub(super) fn slot_mut(&mut self, id: AttributeId) -> Option<&mut Slot> {
        let index = self.position(id)?;
        self.slots.get_mut(index)
    }

    /// The set that declares the attribute a plain name resolves to.
    pub fn set_of(&self, id: AttributeId) -> Option<SetId> {
        let slot = self.slots.get(self.position(id)?)?;
        self.sets
            .iter()
            .find(|held| held.handle == slot.set)
            .map(|held| held.name)
    }

    /// Change the number one modifier of one application holds.
    pub fn set_magnitude(&mut self, application: u64, modifier: u32, magnitude: f64) {
        for term in &mut self.contributions {
            if term.application == application && term.modifier_index == modifier {
                term.magnitude = magnitude;
            }
        }
    }

    pub fn is_ambiguous(&self, id: AttributeId) -> bool {
        self.slots.iter().filter(|slot| slot.id == id).count() > 1
    }

    pub fn base(&self, id: AttributeId) -> Option<f64> {
        self.slot(id).map(|slot| slot.base)
    }

    pub fn current(&self, id: AttributeId) -> Option<f64> {
        self.slot(id).map(|slot| slot.current)
    }

    pub fn is_meta(&self, id: AttributeId) -> bool {
        self.slot(id).is_some_and(|slot| slot.meta)
    }

    pub(super) fn referenced(&self, reference: AttributeRef) -> Option<usize> {
        let Some(name) = reference.set else {
            if self.is_ambiguous(reference.attribute) {
                return None;
            }
            return self.position(reference.attribute);
        };
        self.slots.iter().position(|slot| {
            slot.id == reference.attribute
                && self
                    .sets
                    .iter()
                    .any(|set| set.handle == slot.set && set.name == name)
        })
    }

    /// The values a reference names. A bare name two sets declare names none.
    /// Every attribute held, in the order they were declared.
    pub fn readings(&self) -> impl Iterator<Item = (AttributeId, Reading)> + '_ {
        self.slots.iter().map(|slot| {
            let reading = Reading {
                base: slot.base,
                current: slot.current,
                meta: slot.meta,
            };
            (slot.id, reading)
        })
    }

    pub fn read(&self, reference: AttributeRef) -> Option<Reading> {
        let slot = self.slots.get(self.referenced(reference)?)?;
        Some(Reading {
            base: slot.base,
            current: slot.current,
            meta: slot.meta,
        })
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    pub fn set_profile(&mut self, profile: Profile) {
        self.profile = profile;
    }

    /// Add all of `arriving`, or none when they do not fit.
    pub fn add_contributions(&mut self, arriving: &[Contribution]) -> Result<(), AttributeError> {
        if self.contributions.len() + arriving.len() > self.contribution_capacity {
            return Err(AttributeError::Full);
        }
        for term in arriving {
            if let Some(slot) = self.slots.iter_mut().find(|s| s.id == term.attribute) {
                slot.replicated = false;
            }
            let end = self
                .contributions
                .partition_point(|held| held.attribute <= term.attribute);
            self.contributions.insert(end, *term);
        }
        Ok(())
    }

    pub fn remove_contributions_of(&mut self, application: u64) {
        self.contributions
            .retain(|term| term.application != application);
    }

    pub fn clear_contributions(&mut self) {
        self.contributions.clear();
    }

    pub fn contribution_count(&self) -> usize {
        self.contributions.len()
    }

    /// The modifiers standing on one attribute, in the order they arrived.
    pub fn contributions(&self, id: AttributeId) -> &[Contribution] {
        let start = self
            .contributions
            .partition_point(|term| term.attribute < id);
        let end = self
            .contributions
            .partition_point(|term| term.attribute <= id);
        match self.contributions.get(start..end) {
            Some(run) => run,
            None => &[],
        }
    }
}
