//! The requests a strict client has sent and not had answered.

use super::{Message, MessageKind, NetEntityId, PredictionKey};
use crate::identity::DefinitionId;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroI64;

pub(super) const CAPACITY: usize = 128;
pub(super) const TIMEOUT_MSEC: u64 = 10_000;
const TERMINAL_TIMEOUT_MSEC: u64 = 60_000;

#[derive(Clone, Debug)]
pub(super) struct Intent {
    pub entity: NetEntityId,
    pub definition: DefinitionId,
    pub key: PredictionKey,
    pub retry_at: u64,
    pub deadline: u64,
    /// The run the authority gave it, once it agreed.
    pub admitted_run: Option<NonZeroI64>,
    pub ancestors: Vec<i64>,
    /// What it predicted was undone with a prediction it was made under.
    pub prediction_reversed: bool,
}

impl Intent {
    pub fn request(&self) -> Message {
        let mut made = Message::new(MessageKind::ActivationRequest, self.entity);
        made.definition = Some(self.definition);
        made.prediction = Some(self.key);
        made
    }
}

#[derive(Debug, Default)]
pub(super) struct Intents {
    pending: BTreeMap<i64, Intent>,
    retry_cursor: usize,
}

impl Intents {
    pub fn has_capacity(&self) -> bool {
        self.pending.len() < CAPACITY
    }

    pub fn admit(&mut self, intent: Intent) -> bool {
        let room = self.has_capacity();
        if room {
            self.pending.insert(intent.key.value.get(), intent);
        }
        room
    }

    /// The request this answer is to.
    pub fn answered(&self, message: &Message) -> Option<&Intent> {
        let key = message.prediction?;
        self.pending.get(&key.value.get()).filter(|held| {
            held.key == key
                && held.entity == message.entity
                && Some(held.definition) == message.definition
        })
    }

    pub fn admit_run(&mut self, key: PredictionKey, run: NonZeroI64, now: u64, retry: u64) {
        if let Some(held) = self.pending.get_mut(&key.value.get())
            && held.admitted_run.is_none()
        {
            held.admitted_run = Some(run);
            held.deadline = now + TERMINAL_TIMEOUT_MSEC;
            held.retry_at = now + retry;
        }
    }

    pub fn remove(&mut self, key: PredictionKey) {
        self.pending.remove(&key.value.get());
    }

    pub fn keys(&self) -> BTreeSet<i64> {
        self.pending.keys().copied().collect()
    }

    /// Note the requests made under a refused one, and whose they were.
    pub fn invalidate_under(&mut self, key: PredictionKey) -> BTreeSet<NetEntityId> {
        let mut entities = BTreeSet::new();
        for held in self.pending.values_mut() {
            if held.admitted_run.is_none() && held.ancestors.contains(&key.value.get()) {
                held.prediction_reversed = true;
                entities.insert(held.entity);
            }
        }
        entities
    }

    pub fn expired(&mut self, now: u64) -> Vec<Intent> {
        let late: Vec<i64> = self
            .pending
            .iter()
            .filter(|(_, held)| now >= held.deadline)
            .map(|(key, _)| *key)
            .collect();
        late.iter()
            .filter_map(|key| self.pending.remove(key))
            .collect()
    }

    /// The requests to say again, a few at a time and in turn.
    pub fn retries(&mut self, now: u64, retry: u64, most: usize) -> Vec<Message> {
        let keys: Vec<i64> = self.pending.keys().copied().collect();
        let mut again = Vec::new();
        for key in super::stream::turn(&keys, &mut self.retry_cursor, most) {
            if let Some(held) = self.pending.get_mut(&key)
                && now >= held.retry_at
                && now < held.deadline
            {
                held.retry_at = now + retry;
                again.push(held.request());
            }
        }
        again
    }

    pub fn drain(&mut self) -> Vec<Intent> {
        std::mem::take(&mut self.pending).into_values().collect()
    }

    pub fn forget_entity(&mut self, entity: NetEntityId) {
        self.pending.retain(|_, held| held.entity != entity);
    }
}
