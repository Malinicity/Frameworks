//! What each end remembers about the states it has sent and taken.

use super::{NetEntityId, NetState, PeerId};
use std::collections::BTreeMap;

pub(super) const RETRY_MSEC: u64 = 500;
pub(super) const POLL_EVERY_MSEC: u64 = 100;
pub(super) const POLL_BUDGET: usize = 32;
pub(super) const MAX_STREAMS: usize = 4096;
pub(super) const MAX_RECOVERIES: usize = 4096;

/// What the authority has told one peer about one entity.
#[derive(Clone, Debug, Default)]
pub(super) struct DeliveryStream {
    /// How much the peer is shown; a change starts the stream over.
    pub visibility: i32,
    pub resync_ticket: i64,
    pub resync_at: u64,
    pub pending_ticket: i64,
    pub confirmed: Option<NetState>,
    pub confirmed_sequence: i64,
    pub pending: Option<NetState>,
    pub pending_sequence: i64,
    pub retry_at: u64,
    pub needs_snapshot: bool,
}

impl DeliveryStream {
    /// Nothing sent can be built on: the next one is whole.
    pub fn lost(&mut self, ticket: i64, now: u64) {
        self.pending = None;
        self.pending_sequence = 0;
        self.pending_ticket = ticket;
        self.confirmed = None;
        self.confirmed_sequence = 0;
        self.needs_snapshot = true;
        self.retry_at = now + RETRY_MSEC;
    }
}

/// A whole state the client is waiting for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Recovery {
    pub ticket: i64,
    pub retry_at: u64,
}

#[derive(Debug, Default)]
pub(super) struct Streams {
    pub sent: BTreeMap<(NetEntityId, PeerId), DeliveryStream>,
    /// The number of the last state sent about each entity.
    pub counted: BTreeMap<NetEntityId, i64>,
    pub applied: BTreeMap<NetEntityId, i64>,
    pub received: BTreeMap<NetEntityId, NetState>,
    pub recoveries: BTreeMap<NetEntityId, Recovery>,
    pub next_ticket: i64,
    pub next_poll: u64,
    pub recovery_cursor: usize,
    pub stream_cursor: usize,
}

impl Streams {
    pub fn forget(&mut self, entity: NetEntityId) {
        self.recoveries.remove(&entity);
        self.counted.remove(&entity);
        self.applied.remove(&entity);
        self.received.remove(&entity);
        self.sent.retain(|(held, _), _| *held != entity);
    }

    pub fn forget_peer(&mut self, peer: PeerId) {
        self.sent.retain(|(_, held), _| *held != peer);
    }

    /// Forget what was taken from an authority that is gone.
    pub fn reset(&mut self) {
        self.sent.clear();
        self.applied.clear();
        self.received.clear();
        self.recoveries.clear();
        self.next_poll = 0;
    }
}

/// The next `most` keys of a round over `keys`, moving `cursor` along.
pub(super) fn turn<K: Copy>(keys: &[K], cursor: &mut usize, most: usize) -> Vec<K> {
    let count = most.min(keys.len());
    let start = *cursor;
    *cursor = start.wrapping_add(count);
    keys.iter()
        .cycle()
        .skip(start % keys.len().max(1))
        .take(count)
        .copied()
        .collect()
}
