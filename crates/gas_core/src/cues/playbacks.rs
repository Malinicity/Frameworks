//! The cues that are playing, each with whatever the host plays it with.

use super::CueFlags;
use crate::effects::Actor;
use crate::tags::TagId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CueKey {
    pub tag: TagId,
    pub target: Actor,
    pub instigator: Option<Actor>,
    pub source_object: Option<Actor>,
}

#[derive(Debug)]
pub struct CuePlaybacks<T> {
    running: Vec<(u64, CueKey, T)>,
    last: u64,
}

impl<T> Default for CuePlaybacks<T> {
    fn default() -> Self {
        Self {
            running: Vec::new(),
            last: 0,
        }
    }
}

impl<T> CuePlaybacks<T> {
    pub fn begin(&mut self, key: CueKey, value: T) -> u64 {
        self.last += 1;
        self.running.push((self.last, key, value));
        self.last
    }

    pub fn end(&mut self, id: u64) -> Option<(CueKey, T)> {
        let position = self.running.iter().position(|entry| entry.0 == id)?;
        let (_, key, value) = self.running.remove(position);
        Some((key, value))
    }

    /// End every playback whose value `matches`.
    pub fn end_where(&mut self, matches: impl Fn(&T) -> bool) {
        self.running.retain(|entry| !matches(&entry.2));
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut T> {
        self.running
            .iter_mut()
            .find(|entry| entry.0 == id)
            .map(|entry| &mut entry.2)
    }

    /// Everything playing, oldest first, for the host to move along.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.running.iter_mut().map(|entry| &mut entry.2)
    }

    pub fn ids_for(&self, target: Actor) -> impl Iterator<Item = u64> + '_ {
        self.running
            .iter()
            .filter(move |entry| entry.1.target == target)
            .map(|entry| entry.0)
    }

    pub fn is_running(&self, target: Actor, tag: TagId) -> bool {
        self.running
            .iter()
            .any(|entry| entry.1.target == target && entry.1.tag == tag)
    }

    /// The playback that stands for `key`, when the handler wants only one.
    pub fn matching(&self, key: &CueKey, flags: &CueFlags) -> Option<u64> {
        if !flags.unique_per_instigator && !flags.unique_per_source_object {
            return None;
        }
        self.running
            .iter()
            .find(|entry| {
                let held = &entry.1;
                held.tag == key.tag
                    && held.target == key.target
                    && (!flags.unique_per_instigator || held.instigator == key.instigator)
                    && (!flags.unique_per_source_object || held.source_object == key.source_object)
            })
            .map(|entry| entry.0)
    }
}
