//! Taking what the authority tells, in order and whole.

use super::{AUTHORITY_PEER, Session};
use crate::net::state::MOST_TOTAL_ENTRIES;
use crate::net::{
    Batch, Body, Message, MessageKind, NetEntityId, NetNotice, NetRefusal, NetState, apply,
    delta_between,
};
use crate::world::World;

impl Session {
    fn follows(&self, message: &Message, previous: i64) -> bool {
        let Body::State(state) = &message.body else {
            return false;
        };
        if !message.kind.is_state() || !state.fits_limits() || message.sequence <= previous {
            return false;
        }
        let whole =
            message.kind == MessageKind::StateSnapshot && !state.delta && message.baseline == 0;
        match self.streams.recoveries.get(&message.entity) {
            Some(recovery) => whole && message.ticket == recovery.ticket,
            None if message.ticket != 0 => false,
            None if message.kind == MessageKind::StateDelta => {
                state.delta && previous > 0 && message.baseline == previous
            }
            None => !state.delta && message.baseline == 0,
        }
    }

    fn applied(&self, id: NetEntityId) -> i64 {
        match self.streams.applied.get(&id) {
            Some(sequence) => *sequence,
            None => 0,
        }
    }

    /// Take a state, or only say whether it would be taken.
    pub(super) fn take_state(
        &mut self,
        world: &mut World,
        message: &Message,
        commit: bool,
    ) -> Result<(), NetRefusal> {
        let id = message.entity;
        let known = self.registry.entity(id).is_some_and(|e| world.contains(e));
        let previous = self.applied(id);
        let repeated = known
            && previous > 0
            && message.sequence == previous
            && message.kind.is_state()
            && self.streams.received.contains_key(&id);
        if repeated {
            if commit {
                self.acknowledge_to_authority(id, message.sequence);
                return Ok(());
            }
            return Err(NetRefusal::OutOfOrder);
        }
        if !known || !self.follows(message, previous) {
            let reason = if !known {
                NetRefusal::UnknownEntity
            } else if message.sequence <= previous {
                NetRefusal::OutOfOrder
            } else {
                NetRefusal::NothingToUpdate
            };
            if commit && known && message.sequence > previous {
                self.request_reconciliation(id);
            }
            return Err(reason);
        }
        if !commit {
            return Ok(());
        }
        let Body::State(change) = &message.body else {
            return Err(NetRefusal::Incomplete);
        };
        let staged = match self.streams.received.get(&id) {
            Some(before) => before.merged(change),
            None => (**change).clone(),
        };
        if !staged.fits_limits() {
            self.request_reconciliation(id);
            return Err(NetRefusal::Policy);
        }
        self.commit_state(world, message, change, staged)
    }

    /// Take several states of one entity as one.
    pub(super) fn take_states(
        &mut self,
        world: &mut World,
        batch: &[Message],
    ) -> Result<(), NetRefusal> {
        let refused = Err(NetRefusal::BatchMemberRefused);
        let Some(first) = batch.first() else {
            return refused;
        };
        let id = first.entity;
        if batch.len() > Batch::MOST_MESSAGES || self.streams.recoveries.contains_key(&id) {
            return refused;
        }
        let before = self.streams.received.get(&id).cloned();
        let mut staged = before.clone();
        let mut previous = self.applied(id);
        let mut whole = false;
        let mut remaining = MOST_TOTAL_ENTRIES;
        for member in batch {
            let Body::State(change) = &member.body else {
                return refused;
            };
            if member.entity != id || !self.follows(member, previous) {
                return refused;
            }
            let Some(left) = remaining.checked_sub(change.entry_count()) else {
                return refused;
            };
            remaining = left;
            let next = match &staged {
                Some(held) => held.merged(change),
                None => (**change).clone(),
            };
            if !next.fits_limits() {
                return refused;
            }
            staged = Some(next);
            previous = member.sequence;
            whole |= !change.delta;
        }
        let Some(staged) = staged else {
            return refused;
        };
        let mut joined = Message::new(MessageKind::StateDelta, id);
        joined.sequence = previous;
        let change = match &before {
            Some(before) if !whole => delta_between(before, &staged),
            _ => staged.clone(),
        };
        self.commit_state(world, &joined, &change, staged)
    }

    fn commit_state(
        &mut self,
        world: &mut World,
        message: &Message,
        change: &NetState,
        staged: NetState,
    ) -> Result<(), NetRefusal> {
        let id = message.entity;
        let entity = self.registry.entity(id).ok_or(NetRefusal::UnknownEntity)?;
        if !apply(change, world, &self.catalog, entity) {
            self.streams.received.remove(&id);
            self.renew_recovery(id);
            return Err(NetRefusal::NothingToUpdate);
        }
        let recovered = self
            .streams
            .recoveries
            .get(&id)
            .is_some_and(|recovery| recovery.ticket == message.ticket);
        if recovered {
            self.streams.recoveries.remove(&id);
        }
        self.streams.applied.insert(id, message.sequence);
        if !self.streams.recoveries.contains_key(&id) {
            self.streams.received.insert(id, staged);
        }
        let started = change.running_abilities.iter().map(|held| (held, true));
        let stopped = change.stopped_abilities.iter().map(|held| (held, false));
        for (&definition, running) in started.chain(stopped) {
            self.note(NetNotice::ActivationReplicated {
                entity: id,
                definition,
                running,
            });
        }
        self.note(NetNotice::StateApplied {
            entity: id,
            state: change.clone(),
        });
        if !self.streams.recoveries.contains_key(&id) {
            self.acknowledge_to_authority(id, message.sequence);
        }
        Ok(())
    }

    fn acknowledge_to_authority(&mut self, id: NetEntityId, sequence: i64) {
        let mut ack = Message::new(MessageKind::StateAck, id);
        ack.sequence = sequence;
        // A lost acknowledgement makes the authority say the state again.
        let _sent = self.publish(ack, Some(AUTHORITY_PEER));
    }
}
