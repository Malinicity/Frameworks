//! The state of one entity as it travels: all of it, or what changed.

use crate::identity::DefinitionId;
use std::collections::BTreeSet;
use std::rc::Rc;

pub(super) const MOST_TAG_COUNT: u32 = 1023;
pub(super) const MOST_ENTRIES: usize = 1023;
pub(crate) const MOST_TAG_MUTATIONS: u64 = 8192;
pub(super) const MOST_TOTAL_ENTRIES: usize = 8192;

#[derive(Clone, Debug, PartialEq)]
pub struct EffectState {
    /// The number the authority knows this application by; never zero.
    pub id: u64,
    pub definition: DefinitionId,
    pub stacks: i64,
    pub seconds: f64,
    pub turns: i64,
    pub inhibited: bool,
}

impl EffectState {
    pub fn new(id: u64, definition: DefinitionId) -> Self {
        Self {
            id,
            definition,
            stacks: 1,
            seconds: 0.0,
            turns: 0,
            inhibited: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetState {
    /// Whether it holds changes over a state the receiver already has.
    pub delta: bool,
    pub attributes: Vec<(Rc<str>, f64)>,
    pub current_attributes: Vec<(Rc<str>, f64)>,
    pub tags: Vec<(Rc<str>, u32)>,
    pub abilities: Vec<DefinitionId>,
    pub running_abilities: Vec<DefinitionId>,
    pub effects: Vec<EffectState>,
    pub cues: Vec<Rc<str>>,
    pub removed_tags: Vec<Rc<str>>,
    pub revoked_abilities: Vec<DefinitionId>,
    pub stopped_abilities: Vec<DefinitionId>,
    pub ended_effects: Vec<u64>,
    pub ended_cues: Vec<Rc<str>>,
}

impl NetState {
    pub fn snapshot() -> Self {
        Self::default()
    }

    pub fn delta() -> Self {
        Self {
            delta: true,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entry_count() == 0
    }

    pub fn entry_count(&self) -> usize {
        self.lengths().iter().sum()
    }

    fn lengths(&self) -> [usize; 12] {
        [
            self.attributes.len(),
            self.current_attributes.len(),
            self.tags.len(),
            self.abilities.len(),
            self.running_abilities.len(),
            self.effects.len(),
            self.cues.len(),
            self.removed_tags.len(),
            self.revoked_abilities.len(),
            self.stopped_abilities.len(),
            self.ended_effects.len(),
            self.ended_cues.len(),
        ]
    }

    pub fn fits_limits(&self) -> bool {
        let finite = |values: &[(Rc<str>, f64)]| {
            values.iter().all(|(name, value)| {
                !name.is_empty() && value.is_finite() && value.abs() <= f64::from(f32::MAX)
            })
        };
        let counted = self
            .tags
            .iter()
            .all(|(tag, count)| !tag.is_empty() && *count <= MOST_TAG_COUNT);
        let mutations: u64 = self.tags.iter().map(|(_, count)| u64::from(*count)).sum();
        let mut seen = BTreeSet::new();
        counted
            && mutations <= MOST_TAG_MUTATIONS
            && finite(&self.attributes)
            && finite(&self.current_attributes)
            && self.lengths().iter().all(|&length| length <= MOST_ENTRIES)
            && self.entry_count() <= MOST_TOTAL_ENTRIES
            && self.effects.iter().all(|effect| {
                effect.id != 0 && effect.seconds.is_finite() && seen.insert(effect.id)
            })
    }

    /// The state that results from `change` arriving over this one.
    pub fn merged(&self, change: &Self) -> Self {
        if !change.delta {
            return change.clone();
        }
        let mut result = self.clone();
        overwrite(&mut result.attributes, &change.attributes);
        overwrite(&mut result.current_attributes, &change.current_attributes);
        overwrite(&mut result.tags, &change.tags);
        result
            .tags
            .retain(|(tag, _)| !change.removed_tags.contains(tag));
        join(
            &mut result.abilities,
            &change.abilities,
            &change.revoked_abilities,
        );
        join(
            &mut result.running_abilities,
            &change.running_abilities,
            &change.stopped_abilities,
        );
        join(&mut result.cues, &change.cues, &change.ended_cues);
        result
            .effects
            .retain(|effect| !change.ended_effects.contains(&effect.id));
        for effect in &change.effects {
            result.effects.retain(|held| held.id != effect.id);
            result.effects.push(effect.clone());
        }
        result
    }
}

fn overwrite<V: Clone>(into: &mut Vec<(Rc<str>, V)>, changed: &[(Rc<str>, V)]) {
    for (name, value) in changed {
        match into.iter_mut().find(|(held, _)| held == name) {
            Some((_, held)) => *held = value.clone(),
            None => into.push((Rc::clone(name), value.clone())),
        }
    }
}

fn join<V: Clone + PartialEq>(into: &mut Vec<V>, added: &[V], removed: &[V]) {
    into.retain(|value| !removed.contains(value));
    for value in added {
        if !into.contains(value) {
            into.push(value.clone());
        }
    }
}
