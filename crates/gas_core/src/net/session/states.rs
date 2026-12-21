//! Telling a peer the state of an entity, and saying it again until it lands.

use super::{Carried, Session};

use crate::net::stream::{
    DeliveryStream, MAX_RECOVERIES, MAX_STREAMS, POLL_BUDGET, POLL_EVERY_MSEC, RETRY_MSEC,
    Recovery, turn,
};
use crate::net::{
    Body, Message, MessageKind, NetEntityId, NetRefusal, NetState, PeerId, delta_between,
};
use crate::world::World;

impl Session {
    /// Tell `peer` everything it may know about an entity.
    pub fn snapshot_for(
        &mut self,
        world: &World,
        id: NetEntityId,
        peer: PeerId,
    ) -> Result<(), NetRefusal> {
        self.tell_state(world, MessageKind::StateSnapshot, id, peer, 0)
    }

    /// Tell `peer` what changed since what it last acknowledged.
    pub fn delta_for(
        &mut self,
        world: &World,
        id: NetEntityId,
        peer: PeerId,
    ) -> Result<(), NetRefusal> {
        self.tell_state(world, MessageKind::StateDelta, id, peer, 0)
    }

    fn visibility(&self, id: NetEntityId, peer: PeerId) -> Option<i32> {
        self.registry.entity(id)?;
        let mode = self.registry.mode_of(id, self.mode) as i32;
        Some(mode * 2 + i32::from(self.registry.is_owned_by(id, peer)))
    }

    /// The stream to `peer`, started over if what it may see changed.
    fn stream(&mut self, id: NetEntityId, peer: PeerId) -> Option<&mut DeliveryStream> {
        let Some(visibility) = self.visibility(id, peer) else {
            self.streams.sent.remove(&(id, peer));
            return None;
        };
        let full = self.streams.sent.len() >= MAX_STREAMS;
        let held = self.streams.sent.get(&(id, peer));
        if held.is_none_or(|held| held.visibility != visibility) {
            let replacing = held.is_some();
            if !replacing && full {
                return None;
            }
            let fresh = DeliveryStream {
                visibility,
                needs_snapshot: replacing,
                ..DeliveryStream::default()
            };
            self.streams.sent.insert((id, peer), fresh);
        }
        self.streams.sent.get_mut(&(id, peer))
    }

    fn reading(&mut self, world: &World, id: NetEntityId, peer: PeerId) -> Option<NetState> {
        let entity = self.registry.entity(id)?;
        let mode = self.registry.mode_of(id, self.mode);
        let owner = self.registry.is_owned_by(id, peer);
        Some(
            self.numbers
                .snapshot(world, &self.catalog, entity, mode, owner),
        )
    }

    fn tell_state(
        &mut self,
        world: &World,
        mut kind: MessageKind,
        id: NetEntityId,
        peer: PeerId,
        mut ticket: i64,
    ) -> Result<(), NetRefusal> {
        if !self.is_authority() || peer <= 0 {
            return Err(NetRefusal::Policy);
        }
        let stream = self.stream(id, peer).ok_or(NetRefusal::UnknownEntity)?;
        if stream.pending.is_some() {
            return self.say_again(id, peer);
        }
        if stream.needs_snapshot {
            kind = MessageKind::StateSnapshot;
            if ticket == 0 {
                ticket = stream.pending_ticket;
            }
        }
        let now = self
            .reading(world, id, peer)
            .ok_or(NetRefusal::UnknownEntity)?;
        let clock = self.clock;
        let stream = self.stream(id, peer).ok_or(NetRefusal::UnknownEntity)?;
        if !now.fits_limits() {
            if stream.needs_snapshot {
                stream.pending_ticket = ticket;
                stream.retry_at = clock + RETRY_MSEC;
            }
            return Err(NetRefusal::Policy);
        }
        let mut baseline = 0;
        let sending = match (kind, &stream.confirmed) {
            (MessageKind::StateDelta, Some(confirmed)) => {
                let change = delta_between(confirmed, &now);
                if change.is_empty() {
                    return Err(NetRefusal::NothingToUpdate);
                }
                baseline = stream.confirmed_sequence;
                change
            }
            _ => {
                kind = MessageKind::StateSnapshot;
                now.clone()
            }
        };
        let counted = self.streams.counted.entry(id).or_insert(0);
        *counted += 1;
        let sequence = *counted;
        let mut message = Message::new(kind, id);
        message.body = Body::State(Box::new(sending));
        message.sequence = sequence;
        message.baseline = baseline;
        message.ticket = ticket;
        let stream = self.stream(id, peer).ok_or(NetRefusal::UnknownEntity)?;
        stream.needs_snapshot = false;
        stream.pending = Some(now);
        stream.pending_sequence = sequence;
        stream.pending_ticket = ticket;
        stream.retry_at = clock + RETRY_MSEC;
        self.publish(message, Some(peer)).inspect_err(|_| {
            self.invalidate(&[Carried {
                entity: id,
                peer,
                sequence,
                ticket,
            }]);
        })
    }

    /// Send the unacknowledged state again, whole, once it is due.
    fn say_again(&mut self, id: NetEntityId, peer: PeerId) -> Result<(), NetRefusal> {
        let clock = self.clock;
        let stream = self
            .streams
            .sent
            .get_mut(&(id, peer))
            .ok_or(NetRefusal::UnknownEntity)?;
        let due = stream.pending.as_ref().filter(|_| clock >= stream.retry_at);
        let Some(pending) = due else {
            return Err(NetRefusal::NothingToUpdate);
        };
        let mut message = Message::new(MessageKind::StateSnapshot, id);
        message.body = Body::State(Box::new(pending.clone()));
        message.sequence = stream.pending_sequence;
        message.ticket = stream.pending_ticket;
        stream.retry_at = clock + RETRY_MSEC;
        self.publish(message, Some(peer))
    }

    /// Start over the streams whose state did not leave.
    pub(super) fn invalidate(&mut self, lost: &[Carried]) {
        for held in lost {
            let clock = self.clock;
            let Some(stream) = self.streams.sent.get_mut(&(held.entity, held.peer)) else {
                continue;
            };
            let last = stream.pending_sequence == held.sequence
                || (stream.pending.is_none() && stream.confirmed_sequence == held.sequence);
            if last {
                stream.lost(held.ticket, clock);
            }
        }
    }

    pub(super) fn acknowledge(
        &mut self,
        message: &Message,
        from: PeerId,
    ) -> Result<(), NetRefusal> {
        let visibility = self.visibility(message.entity, from);
        let stream = self
            .streams
            .sent
            .get_mut(&(message.entity, from))
            .ok_or(NetRefusal::OutOfOrder)?;
        if Some(stream.visibility) != visibility {
            if stream.pending_sequence == message.sequence {
                stream.pending_ticket = 0;
            }
            return Err(NetRefusal::OutOfOrder);
        }
        if stream.pending_sequence != message.sequence || stream.pending.is_none() {
            return Err(NetRefusal::OutOfOrder);
        }
        stream.confirmed = stream.pending.take();
        stream.confirmed_sequence = message.sequence;
        stream.pending_sequence = 0;
        stream.pending_ticket = 0;
        stream.retry_at = 0;
        Ok(())
    }

    /// Ask the authority for the whole state of an entity.
    pub fn request_reconciliation(&mut self, id: NetEntityId) -> bool {
        if self.is_authority() {
            return false;
        }
        if self.streams.recoveries.contains_key(&id) {
            return true;
        }
        self.renew_recovery(id)
    }

    pub(super) fn renew_recovery(&mut self, id: NetEntityId) -> bool {
        let known = self.streams.recoveries.contains_key(&id);
        if !known && self.streams.recoveries.len() >= MAX_RECOVERIES {
            return false;
        }
        self.streams.next_ticket += 1;
        let recovery = Recovery {
            ticket: self.streams.next_ticket,
            retry_at: self.clock + RETRY_MSEC,
        };
        self.streams.recoveries.insert(id, recovery);
        self.streams.received.remove(&id);
        self.ask_for_state(id, recovery.ticket);
        true
    }

    fn ask_for_state(&mut self, id: NetEntityId, ticket: i64) {
        let mut request = Message::new(MessageKind::StateResync, id);
        request.ticket = ticket;
        self.send_up(request);
    }

    pub(super) fn honour_resync(
        &mut self,
        world: &World,
        message: &Message,
        peer: PeerId,
    ) -> Result<(), NetRefusal> {
        let clock = self.clock;
        let id = message.entity;
        let stream = self.stream(id, peer).ok_or(NetRefusal::UnknownEntity)?;
        if message.ticket < stream.resync_ticket {
            return Ok(());
        }
        if message.ticket == stream.resync_ticket {
            if stream.pending.is_some() && stream.pending_ticket == stream.resync_ticket {
                // It may not be due yet, and then there is nothing to say.
                let _waits = self.say_again(id, peer);
                return Ok(());
            }
            if stream.confirmed.is_some() {
                return Ok(());
            }
        }
        if clock < stream.resync_at {
            return Err(NetRefusal::Policy);
        }
        stream.resync_ticket = message.ticket;
        stream.resync_at = clock + RETRY_MSEC;
        stream.confirmed = None;
        stream.pending = None;
        self.tell_state(world, MessageKind::StateSnapshot, id, peer, message.ticket)
    }

    pub(super) fn poll_states(&mut self, world: &World) {
        let clock = self.clock;
        if clock < self.streams.next_poll {
            return;
        }
        self.streams.next_poll = clock + POLL_EVERY_MSEC;
        let waiting: Vec<NetEntityId> = self.streams.recoveries.keys().copied().collect();
        for id in turn(&waiting, &mut self.streams.recovery_cursor, POLL_BUDGET) {
            let due = self
                .streams
                .recoveries
                .get_mut(&id)
                .filter(|held| clock >= held.retry_at);
            if let Some(recovery) = due {
                recovery.retry_at = clock + RETRY_MSEC;
                let ticket = recovery.ticket;
                self.ask_for_state(id, ticket);
            }
        }
        let keys: Vec<(NetEntityId, PeerId)> = self.streams.sent.keys().copied().collect();
        for key in turn(&keys, &mut self.streams.stream_cursor, POLL_BUDGET) {
            self.poll_stream(world, key.0, key.1);
        }
    }

    fn poll_stream(&mut self, world: &World, id: NetEntityId, peer: PeerId) {
        let visibility = self.visibility(id, peer);
        let clock = self.clock;
        let Some(stream) = self.streams.sent.get_mut(&(id, peer)) else {
            return;
        };
        let ticket = stream.pending_ticket;
        let owes = stream.pending.is_some() || stream.needs_snapshot;
        let snapshot = if visibility != Some(stream.visibility) {
            if visibility.is_none() {
                self.streams.sent.remove(&(id, peer));
                return;
            }
            true
        } else if !owes || clock < stream.retry_at {
            return;
        } else if stream.needs_snapshot {
            stream.retry_at = clock + RETRY_MSEC;
            true
        } else {
            false
        };
        // A refusal is already noted by the publication.
        let _sent = if snapshot {
            self.tell_state(world, MessageKind::StateSnapshot, id, peer, ticket)
        } else {
            self.say_again(id, peer)
        };
    }
}
